import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Iterator;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Predicate;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderGetter;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.IdMap;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.data.registries.VanillaRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.level.WorldGenRegion;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.tags.TagLoader;
import net.minecraft.util.StaticCache2D;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.StructureManager;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.BiomeManager;
import net.minecraft.world.level.biome.Biomes;
import net.minecraft.world.level.biome.CachedChunkBiomeResolver;
import net.minecraft.world.level.biome.MultiNoiseBiomeSource;
import net.minecraft.world.level.biome.MultiNoiseBiomeSourceParameterList;
import net.minecraft.world.level.biome.MultiNoiseBiomeSourceParameterLists;
import net.minecraft.world.level.biome.NoiseBiomeChunk;
import net.minecraft.world.level.biome.NoiseBiomeResolver;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.ChunkGenerator;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.chunk.Strategy;
import net.minecraft.world.level.chunk.UpgradeData;
import net.minecraft.world.level.chunk.status.ChunkPyramid;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.NoiseSettings;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.blending.Blender;
import net.minecraft.world.level.levelgen.structure.Structure;
import net.minecraft.world.level.levelgen.structure.StructureStart;

final class LightTerrain {
    static final int MIN_Y = -64;
    static final int HEIGHT = 384;
    static PalettedContainerFactory containers;
    static HolderLookup.Provider lookup;
    static Method doCreateNoiseBiomes;
    static Method buildTerrain;
    static NoiseBasedChunkGenerator overworld;
    static NoiseGeneratorSettings overworldSettings;
    static final Map<Long, RandomState> states = new HashMap<>();
    static final Map<Long, ProtoChunk> carverChunks = new HashMap<>();
    static final StructureManager NO_STRUCTURES = new StructureManager(null, null, null) {
        @Override
        public List<StructureStart> startsForStructure(int sectionX, int sectionZ, Predicate<Structure> matcher) {
            return List.of();
        }
    };

    static void setUp() throws ReflectiveOperationException {
        doCreateNoiseBiomes = ChunkGenerator.class.getDeclaredMethod(
            "doCreateNoiseBiomes", Blender.class, RandomState.class, ProtoChunk.class, PalettedContainerFactory.class
        );
        doCreateNoiseBiomes.setAccessible(true);
        buildTerrain = NoiseBasedChunkGenerator.class.getDeclaredMethod(
            "buildTerrain", ChunkAccess.class, Blender.class, RandomState.class, StructureManager.class, WorldGenRegion.class, Set.class, NoiseSettings.class
        );
        buildTerrain.setAccessible(true);
        MultiPackResourceManager resources = new MultiPackResourceManager(PackType.SERVER_DATA, List.of(ServerPacksSource.createVanillaPackSource().fullResources()));
        TagLoader.loadTagsForExistingRegistries(resources, new RegistryAccess.ImmutableRegistryAccess(List.<Registry<?>>of(BuiltInRegistries.BLOCK))).forEach(Registry.PendingTags::apply);
        lookup = VanillaRegistries.createWorldLookup();
        HolderLookup.RegistryLookup<Biome> biomes = lookup.lookupOrThrow(Registries.BIOME);
        IdMap<Holder<Biome>> ids = biomeIds(biomes);
        containers = new PalettedContainerFactory(
            Strategy.createForBlockStates(Block.BLOCK_STATE_REGISTRY), Blocks.AIR.defaultBlockState(), null,
            biomes.getOrThrow(Biomes.PLAINS), Strategy.createForNoiseBiomes(ids), null, Strategy.createForBiomes(ids), null
        );
        HolderGetter<NoiseGeneratorSettings> settings = lookup.lookupOrThrow(Registries.NOISE_SETTINGS);
        Holder<NoiseGeneratorSettings> overworldHolder = settings.getOrThrow(ResourceKey.create(Registries.NOISE_SETTINGS, Identifier.withDefaultNamespace("overworld")));
        overworldSettings = overworldHolder.value();
        HolderGetter<MultiNoiseBiomeSourceParameterList> presets = lookup.lookupOrThrow(Registries.MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST);
        overworld = new NoiseBasedChunkGenerator(MultiNoiseBiomeSource.createFromPreset(presets.getOrThrow(MultiNoiseBiomeSourceParameterLists.OVERWORLD)), overworldHolder);
    }

    static ProtoChunk empty(ChunkPos pos, LevelHeightAccessor heights) {
        return new ProtoChunk(pos, UpgradeData.EMPTY, heights, containers, null);
    }

    static ProtoChunk generate(long seed, int chunkX, int chunkZ) throws Exception {
        RandomState state = states.computeIfAbsent(seed, s -> RandomState.createForTesting(lookup.lookupOrThrow(Registries.NOISE), s, overworldSettings));
        ProtoChunk[] chunks = new ProtoChunk[9];
        for (int i = 0; i < 9; i++) {
            chunks[i] = empty(new ChunkPos(chunkX + i % 3 - 1, chunkZ + i / 3 - 1), LevelHeightAccessor.create(MIN_Y, HEIGHT));
            doCreateNoiseBiomes.invoke(overworld, Blender.empty(), state, chunks[i], containers);
            chunks[i].setPersistedStatus(ChunkStatus.NOISE_BIOMES);
        }
        ProtoChunk center = chunks[4];
        center.fillBiomes(new CachedChunkBiomeResolver(center, noiseBiomes(chunks), BiomeManager.obfuscateSeed(seed)));
        center.setPersistedStatus(ChunkStatus.BIOMES);
        NoiseSettings noise = overworldSettings.noiseSettings().clampToHeightAccessor(center.getHeightAccessorForGeneration());
        Set<Holder<Biome>> possible = center.collectBiomesInPalette(new HashSet<>());
        buildTerrain.invoke(overworld, center, Blender.empty(), state, NO_STRUCTURES, carverRegion(center), possible, noise);
        return center;
    }

    static NoiseBiomeResolver noiseBiomes(ProtoChunk[] chunks) {
        ChunkPos pos = chunks[4].getPos();
        return (quartX, quartY, quartZ) -> {
            int dx = (quartX >> 2) - pos.x() + 1;
            int dz = (quartZ >> 2) - pos.z() + 1;
            if (dx < 0 || dx > 2 || dz < 0 || dz > 2) {
                throw new IllegalStateException("the biome at quart " + quartX + "," + quartZ + " is outside the region");
            }
            NoiseBiomeChunk noise = chunks[dz * 3 + dx].getNoiseBiomeChunk();
            return noise.getNoiseBiome(quartX, quartY, quartZ);
        };
    }

    static void setField(Object target, String name, Object value) throws Exception {
        Field field = target.getClass().getDeclaredField(name);
        field.setAccessible(true);
        field.set(target, value);
    }

    static WorldGenRegion carverRegion(ProtoChunk center) throws Exception {
        Field theUnsafe = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        theUnsafe.setAccessible(true);
        sun.misc.Unsafe unsafe = (sun.misc.Unsafe) theUnsafe.get(null);
        ChunkPos centerPos = center.getPos();
        LevelHeightAccessor height = LevelHeightAccessor.create(MIN_Y, HEIGHT);
        StaticCache2D<ChunkAccess> cache = StaticCache2D.create(centerPos.x(), centerPos.z(), 8, (x, z) ->
            carverChunks.computeIfAbsent(((long) x << 32) | (z & 0xFFFFFFFFL), key -> empty(new ChunkPos(x, z), height)));
        WorldGenRegion region = (WorldGenRegion) unsafe.allocateInstance(WorldGenRegion.class);
        setField(region, "cache", cache);
        setField(region, "center", center);
        setField(region, "generatingStep", ChunkPyramid.GENERATION_PYRAMID.getStepTo(ChunkStatus.TERRAIN));
        return region;
    }

    static IdMap<Holder<Biome>> biomeIds(HolderLookup.RegistryLookup<Biome> biomes) {
        List<Holder<Biome>> holders = new ArrayList<>(biomes.listElements().toList());
        Map<ResourceKey<Biome>, Integer> ids = new HashMap<>();
        for (int i = 0; i < holders.size(); i++) {
            ids.put(holders.get(i).unwrapKey().orElseThrow(), i);
        }
        return new IdMap<>() {
            public int getId(Holder<Biome> holder) {
                return ids.getOrDefault(holder.unwrapKey().orElseThrow(), -1);
            }

            public Holder<Biome> byId(int id) {
                return id >= 0 && id < holders.size() ? holders.get(id) : null;
            }

            public int size() {
                return holders.size();
            }

            public Iterator<Holder<Biome>> iterator() {
                return holders.iterator();
            }
        };
    }
}
