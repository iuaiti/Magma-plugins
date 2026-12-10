import it.unimi.dsi.fastutil.shorts.ShortList;
import java.io.BufferedOutputStream;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.Iterator;
import java.util.List;
import java.util.Map;
import java.util.HashSet;
import java.util.Set;
import com.mojang.datafixers.util.Pair;
import java.util.function.Predicate;
import net.minecraft.world.level.StructureManager;
import net.minecraft.world.level.biome.CachedChunkBiomeResolver;
import net.minecraft.world.level.biome.NoiseBiomeChunk;
import net.minecraft.world.level.biome.NoiseBiomeResolver;
import net.minecraft.world.level.chunk.PalettedContainerRO;
import net.minecraft.world.level.levelgen.structure.Structure;
import net.minecraft.world.level.levelgen.structure.StructureStart;
import net.minecraft.SharedConstants;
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
import net.minecraft.server.Bootstrap;
import net.minecraft.server.level.WorldGenRegion;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.tags.TagLoader;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.BiomeManager;
import net.minecraft.world.level.biome.BiomeSource;
import net.minecraft.world.level.biome.Biomes;
import net.minecraft.world.level.biome.Climate;
import net.minecraft.world.level.biome.MultiNoiseBiomeSource;
import net.minecraft.world.level.biome.MultiNoiseBiomeSourceParameterList;
import net.minecraft.world.level.biome.MultiNoiseBiomeSourceParameterLists;
import net.minecraft.world.level.biome.TheEndBiomeSource;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.ChunkGenerator;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.chunk.Strategy;
import net.minecraft.world.level.chunk.UpgradeData;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.NoiseSettings;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.blending.Blender;
import net.minecraft.world.level.levelgen.synth.NormalNoise;

public class ChunkParity {
    static final long[] SEEDS = {0L, 1L, -1L, 42L, 123456789L, -8935476845738935L};
    static final String[] SETTINGS = {"overworld", "nether", "end", "caves", "floating_islands", "amplified", "large_biomes"};
    static final int[][] CHUNKS = {{0, 0}, {-1, -1}, {-3, -7}, {5, 12}, {100, -40}, {-1234567, 1500000}};
    static final int[][] FEATURE_CHUNKS = {
        {-136, 147}, {5, -219}, {37, -109}, {26, -111}, {-90, -143}, {23, -19}, {-1, -11},
        {41, 52}, {-211, 205}, {-39, -62}, {-114, 145}, {-32, -20}, {-24, -24}, {-12, 9}, {0, 18}
    };
    static final int[][] COLUMNS = {{0, 0}, {7, 9}, {15, 15}, {3, 12}};
    static PrintStream out;
    static Method doCreateNoiseBiomes;
    static Method buildTerrain;
    static PalettedContainerFactory containers;

    record Generator(NoiseBasedChunkGenerator generator, NoiseGeneratorSettings settings, int minY, int height) {}

    static int[] dimension(String settings) {
        return switch (settings) {
            case "nether", "end" -> new int[] {0, 256};
            default -> new int[] {-64, 384};
        };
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

    static void climate(String name, Holder<MultiNoiseBiomeSourceParameterList> preset) {
        List<Pair<Climate.ParameterPoint, Holder<Biome>>> values = preset.value().parameters().values();
        for (int i = 0; i < values.size(); i++) {
            Climate.ParameterPoint point = values.get(i).getFirst();
            StringBuilder line = new StringBuilder("climate " + name + " " + i + " " + biomeName(values.get(i).getSecond()));
            for (Climate.Parameter parameter : List.of(point.temperature(), point.humidity(), point.continentalness(), point.erosion(), point.depth(), point.weirdness())) {
                line.append(' ').append(parameter.min()).append(',').append(parameter.max());
            }
            line.append(' ').append(point.offset());
            out.println(line);
        }
    }

    static String biomeName(Holder<Biome> biome) {
        return biome.unwrapKey().orElseThrow().identifier().toString();
    }

    static ProtoChunk[] region(RandomState state, Generator generator, int chunkX, int chunkZ) throws Exception {
        ProtoChunk[] chunks = new ProtoChunk[9];
        for (int i = 0; i < 9; i++) {
            ChunkPos pos = new ChunkPos(chunkX + i % 3 - 1, chunkZ + i / 3 - 1);
            chunks[i] = new ProtoChunk(pos, UpgradeData.EMPTY, LevelHeightAccessor.create(generator.minY(), generator.height()), containers, null);
            doCreateNoiseBiomes.invoke(generator.generator(), Blender.empty(), state, chunks[i], containers);
            chunks[i].setPersistedStatus(ChunkStatus.NOISE_BIOMES);
        }
        return chunks;
    }

    static void upscale(long seed, ProtoChunk[] chunks) {
        ProtoChunk center = chunks[4];
        ChunkPos pos = center.getPos();
        NoiseBiomeResolver resolver = (quartX, quartY, quartZ) -> {
            int dx = (quartX >> 2) - pos.x() + 1;
            int dz = (quartZ >> 2) - pos.z() + 1;
            if (dx < 0 || dx > 2 || dz < 0 || dz > 2) {
                throw new IllegalStateException("the biome at quart " + quartX + "," + quartZ + " is outside the region");
            }
            ProtoChunk chunk = chunks[dz * 3 + dx];
            NoiseBiomeChunk noise = chunk.getNoiseBiomeChunk();
            return noise != null ? noise.getNoiseBiome(quartX, quartY, quartZ) : chunk.getBiome(quartX << 2, quartY << 2, quartZ << 2);
        };
        center.fillBiomes(new CachedChunkBiomeResolver(center, resolver, BiomeManager.obfuscateSeed(seed)));
        center.setPersistedStatus(ChunkStatus.BIOMES);
    }

    static final Map<Long, ProtoChunk> carverChunks = new HashMap<>();

    static void setField(Object target, String name, Object value) throws Exception {
        Field field = target.getClass().getDeclaredField(name);
        field.setAccessible(true);
        field.set(target, value);
    }

    static WorldGenRegion carverRegion(Generator generator, ProtoChunk center) throws Exception {
        Field theUnsafe = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        theUnsafe.setAccessible(true);
        sun.misc.Unsafe unsafe = (sun.misc.Unsafe) theUnsafe.get(null);
        ChunkPos centerPos = center.getPos();
        LevelHeightAccessor height = LevelHeightAccessor.create(generator.minY(), generator.height());
        net.minecraft.util.StaticCache2D<ChunkAccess> cache = net.minecraft.util.StaticCache2D.create(centerPos.x(), centerPos.z(), 8, (x, z) ->
            carverChunks.computeIfAbsent(((long) x << 32) | (z & 0xFFFFFFFFL), key -> new ProtoChunk(new ChunkPos(x, z), UpgradeData.EMPTY, height, containers, null)));
        WorldGenRegion region = (WorldGenRegion) unsafe.allocateInstance(WorldGenRegion.class);
        setField(region, "cache", cache);
        setField(region, "center", center);
        setField(region, "generatingStep", net.minecraft.world.level.chunk.status.ChunkPyramid.GENERATION_PYRAMID.getStepTo(ChunkStatus.TERRAIN));
        return region;
    }

    static final StructureManager NO_STRUCTURES = new StructureManager(null, null, null) {
        @Override
        public List<StructureStart> startsForStructure(int sectionX, int sectionZ, Predicate<Structure> matcher) {
            return List.of();
        }
    };

    static void terrain(RandomState state, Generator generator, ProtoChunk chunk) throws Exception {
        NoiseSettings noise = generator.settings().noiseSettings().clampToHeightAccessor(chunk.getHeightAccessorForGeneration());
        if (noise.height() > 0) {
            Set<Holder<Biome>> possible = chunk.collectBiomesInPalette(new HashSet<>());
            buildTerrain.invoke(generator.generator(), chunk, Blender.empty(), state, NO_STRUCTURES, carverRegion(generator, chunk), possible, noise);
        }
        Heightmap.primeHeightmaps(chunk, ChunkStatus.FINAL_HEIGHTMAPS);
        Heightmap.copyHeightmap(chunk, Heightmap.Types.WORLD_SURFACE, Heightmap.Types.WORLD_SURFACE_WG);
        Heightmap.copyHeightmap(chunk, Heightmap.Types.OCEAN_FLOOR, Heightmap.Types.OCEAN_FLOOR_WG);
        chunk.setPersistedStatus(ChunkStatus.TERRAIN);
    }

    static String runLength(List<String> values) {
        StringBuilder line = new StringBuilder();
        String previous = null;
        int run = 0;
        for (String value : values) {
            if (value.equals(previous)) {
                run++;
            } else {
                if (previous != null) {
                    line.append(previous).append('*').append(run).append(' ');
                }
                previous = value;
                run = 1;
            }
        }
        return line.append(previous).append('*').append(run).toString();
    }

    static long fnv(long hash, long value) {
        return (hash ^ (value & 0xFFFFFFFFL)) * 0x100000001b3L;
    }

    static void print(String prefix, ProtoChunk chunk) {
        ShortList[] post = chunk.getPostProcessing();
        for (int index = 0; index < chunk.getSectionsCount(); index++) {
            LevelChunkSection section = chunk.getSection(index);
            int sectionY = chunk.getSectionYFromSectionIndex(index);
            long hash = 0xcbf29ce484222325L;
            for (int y = 0; y < 16; y++) {
                for (int z = 0; z < 16; z++) {
                    for (int x = 0; x < 16; x++) {
                        hash = fnv(hash, Block.BLOCK_STATE_REGISTRY.getId(section.getBlockState(x, y, z)));
                    }
                }
            }
            out.println(prefix + " section " + sectionY + " blocks=" + hash);
            NoiseBiomeChunk noiseBiomes = chunk.getNoiseBiomeChunk();
            if (noiseBiomes != null) {
                List<String> quarts = new ArrayList<>();
                int minQuartY = sectionY << 2;
                for (int y = 0; y < 4; y++) {
                    for (int z = 0; z < 4; z++) {
                        for (int x = 0; x < 4; x++) {
                            quarts.add(biomeName(noiseBiomes.getNoiseBiome(chunk.getPos().x() << 2 | x, minQuartY + y, chunk.getPos().z() << 2 | z)));
                        }
                    }
                }
                out.println(prefix + " section " + sectionY + " noise_biomes=" + runLength(quarts));
            }
            PalettedContainerRO<Holder<Biome>> container = section.getBiomes();
            List<String> blocks = new ArrayList<>();
            for (int y = 0; y < 16; y++) {
                for (int z = 0; z < 16; z++) {
                    for (int x = 0; x < 16; x++) {
                        blocks.add(biomeName(container.get(x, y, z)));
                    }
                }
            }
            out.println(prefix + " section " + sectionY + " biomes=" + runLength(blocks));
            List<String> palette = new ArrayList<>();
            container.forEachInPalette(biome -> palette.add(biomeName(biome)));
            out.println(prefix + " section " + sectionY + " biome_palette=" + container.bitsPerEntry() + ":" + String.join(",", palette));
            ShortList marks = post[index];
            long postHash = 0xcbf29ce484222325L;
            int count = 0;
            if (marks != null) {
                for (int i = 0; i < marks.size(); i++) {
                    postHash = fnv(postHash, marks.getShort(i));
                }
                count = marks.size();
            }
            out.println(prefix + " section " + sectionY + " post=" + count + ":" + postHash);
        }
        for (Heightmap.Types type : new Heightmap.Types[] {Heightmap.Types.WORLD_SURFACE_WG, Heightmap.Types.OCEAN_FLOOR_WG}) {
            Heightmap heightmap = chunk.getOrCreateHeightmapUnprimed(type);
            StringBuilder line = new StringBuilder(prefix + " heightmap " + type.getSerializationKey() + "=");
            for (int z = 0; z < 16; z++) {
                for (int x = 0; x < 16; x++) {
                    line.append(heightmap.getFirstAvailable(x, z)).append(x == 15 && z == 15 ? "" : ",");
                }
            }
            out.println(line);
        }
        for (int[] column : COLUMNS) {
            StringBuilder line = new StringBuilder(prefix + " column " + column[0] + "," + column[1] + "=");
            int previous = -1;
            int run = 0;
            for (int index = 0; index < chunk.getSectionsCount(); index++) {
                LevelChunkSection section = chunk.getSection(index);
                for (int y = 0; y < 16; y++) {
                    int id = Block.BLOCK_STATE_REGISTRY.getId(section.getBlockState(column[0], y, column[1]));
                    if (id == previous) {
                        run++;
                    } else {
                        if (previous >= 0) {
                            line.append(previous).append('*').append(run).append(' ');
                        }
                        previous = id;
                        run = 1;
                    }
                }
            }
            line.append(previous).append('*').append(run);
            out.println(line);
        }
    }

    static final Heightmap.Types[] FINAL_HEIGHTMAPS = {
        Heightmap.Types.WORLD_SURFACE, Heightmap.Types.OCEAN_FLOOR, Heightmap.Types.MOTION_BLOCKING, Heightmap.Types.MOTION_BLOCKING_NO_LEAVES
    };

    static void printFinal(String prefix, ProtoChunk chunk) {
        for (Heightmap.Types type : FINAL_HEIGHTMAPS) {
            Heightmap heightmap = chunk.getOrCreateHeightmapUnprimed(type);
            StringBuilder line = new StringBuilder(prefix + " heightmap " + type.getSerializationKey() + "=");
            for (int z = 0; z < 16; z++) {
                for (int x = 0; x < 16; x++) {
                    line.append(heightmap.getFirstAvailable(x, z)).append(x == 15 && z == 15 ? "" : ",");
                }
            }
            out.println(line);
        }
    }

    static Generator generator(HolderLookup.Provider lookup, String name) {
        HolderGetter<NoiseGeneratorSettings> settingsLookup = lookup.lookupOrThrow(Registries.NOISE_SETTINGS);
        Holder<NoiseGeneratorSettings> settings = settingsLookup.getOrThrow(ResourceKey.create(Registries.NOISE_SETTINGS, Identifier.withDefaultNamespace(name)));
        HolderGetter<MultiNoiseBiomeSourceParameterList> presets = lookup.lookupOrThrow(Registries.MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST);
        BiomeSource source = switch (name) {
            case "nether" -> MultiNoiseBiomeSource.createFromPreset(presets.getOrThrow(MultiNoiseBiomeSourceParameterLists.NETHER));
            case "end" -> TheEndBiomeSource.create(lookup.lookupOrThrow(Registries.BIOME));
            default -> MultiNoiseBiomeSource.createFromPreset(presets.getOrThrow(MultiNoiseBiomeSourceParameterLists.OVERWORLD));
        };
        int[] dimension = dimension(name);
        return new Generator(new NoiseBasedChunkGenerator(source, settings), settings.value(), dimension[0], dimension[1]);
    }

    static HolderLookup.Provider setup() throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        out = new PrintStream(new BufferedOutputStream(System.out, 1 << 16), false);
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
        HolderLookup.Provider lookup = VanillaRegistries.createWorldLookup();
        HolderLookup.RegistryLookup<Biome> biomes = lookup.lookupOrThrow(Registries.BIOME);
        IdMap<Holder<Biome>> ids = biomeIds(biomes);
        containers = new PalettedContainerFactory(
            Strategy.createForBlockStates(Block.BLOCK_STATE_REGISTRY), Blocks.AIR.defaultBlockState(), null,
            biomes.getOrThrow(Biomes.PLAINS), Strategy.createForNoiseBiomes(ids), null, Strategy.createForBiomes(ids), null
        );
        return lookup;
    }

    public static void main(String[] args) throws Exception {
        HolderLookup.Provider lookup = setup();
        HolderGetter<MultiNoiseBiomeSourceParameterList> presets = lookup.lookupOrThrow(Registries.MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST);
        climate("minecraft:nether", presets.getOrThrow(MultiNoiseBiomeSourceParameterLists.NETHER));
        climate("minecraft:overworld", presets.getOrThrow(MultiNoiseBiomeSourceParameterLists.OVERWORLD));
        HolderGetter<NormalNoise> noises = lookup.lookupOrThrow(Registries.NOISE);
        for (long seed : SEEDS) {
            for (String name : SETTINGS) {
                Generator generator = generator(lookup, name);
                RandomState state = RandomState.createForTesting(noises, seed, generator.settings());
                carverChunks.clear();
                List<int[]> chunks = new ArrayList<>(List.of(CHUNKS));
                chunks.add(new int[] {(int) Math.floorMod(seed * 31L, 41L) - 20, (int) Math.floorMod(seed * 17L, 37L) - 18});
                if (seed == 0L && name.equals("overworld")) {
                    chunks.addAll(List.of(FEATURE_CHUNKS));
                }
                for (int[] pos : chunks) {
                    String prefix = seed + " " + name + " " + pos[0] + "," + pos[1];
                    ProtoChunk[] region = region(state, generator, pos[0], pos[1]);
                    upscale(seed, region);
                    terrain(state, generator, region[4]);
                    print(prefix + " terrain", region[4]);
                    printFinal(prefix + " terrain", region[4]);
                }
            }
        }
        out.flush();
    }
}
