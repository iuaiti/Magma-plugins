import it.unimi.dsi.fastutil.longs.Long2ObjectOpenHashMap;
import it.unimi.dsi.fastutil.shorts.ShortList;
import java.io.BufferedOutputStream;
import java.io.PrintStream;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.EnumSet;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Iterator;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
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
import net.minecraft.util.StaticCache2D;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.WorldGenLevel;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.NoiseBiomeResolver;
import net.minecraft.world.level.biome.Biomes;
import net.minecraft.world.level.biome.NoiseBiomeChunk;
import net.minecraft.world.level.StructureManager;
import net.minecraft.world.level.biome.MultiNoiseBiomeSource;
import net.minecraft.world.level.biome.MultiNoiseBiomeSourceParameterList;
import net.minecraft.world.level.biome.MultiNoiseBiomeSourceParameterLists;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.CarvingMask;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.ChunkGenerator;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.chunk.Strategy;
import net.minecraft.world.level.chunk.UpgradeData;
import net.minecraft.world.level.chunk.status.ChunkPyramid;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.NoiseSettings;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.blending.Blender;
import net.minecraft.world.level.levelgen.blending.BlendingData;
import net.minecraft.world.level.levelgen.densityfunction.DensityVolume;
import net.minecraft.world.level.levelgen.synth.NormalNoise;

public class BlendParity {
    static final long[] SEEDS = {0L, 20261106L};
    static final int[][] TARGETS = {{0, 0}, {0, 1}, {1, 2}, {3, 4}, {4, 4}, {6, 6}, {1, -3}, {0, -4}, {-1, -7}, {7, 0}, {2, 9}};
    static final int[][] COLUMNS = {{0, 0}, {7, 9}, {15, 15}, {3, 12}};
    static final int MIN_Y = -64;
    static final int HEIGHT = 384;
    static final int RANGE = 7;
    static final String[] OLD_BIOMES = {
        "plains", "desert", "forest", "ocean", "river", "snowy_plains", "jungle", "badlands", "mushroom_fields", "dark_forest", "swamp", "taiga"
    };
    static Block[] SURFACES;
    static Block[] surfaces() {
        return new Block[] {
        Blocks.GRASS_BLOCK, Blocks.SAND, Blocks.GRAVEL, Blocks.STONE, Blocks.SNOW_BLOCK, Blocks.PODZOL,
        Blocks.MYCELIUM, Blocks.TERRACOTTA, Blocks.RED_SAND, Blocks.COARSE_DIRT, Blocks.ANDESITE
        };
    }
    static PrintStream out;
    static Method doCreateNoiseBiomes;
    static Method buildTerrain;
    static Method carvingFilter;
    static Method calculateData;
    static Constructor<Blender> blenderConstructor;
    static PalettedContainerFactory containers;
    static HolderLookup.RegistryLookup<Biome> biomes;
    static final Map<Long, ProtoChunk> world = new HashMap<>();

    static boolean isOld(int x, int z) {
        return x >= -6 && x <= -1 && z >= -6 && z <= 8 || x == 4 && z == 5 || x == 5 && z == 5 || x == 0 && z == -3;
    }

    static long key(int x, int z) {
        return ChunkPos.pack(x, z);
    }

    static BlockState oldBlock(int x, int y, int z, boolean empty) {
        if (y == 0) {
            return Blocks.BEDROCK.defaultBlockState();
        }
        if (empty) {
            return Blocks.AIR.defaultBlockState();
        }
        int h = 52 + Math.floorMod(x * 3 + z * 5, 17) + Math.floorMod(x * z, 7);
        int kind = Math.floorMod(x * 31 + z * 17, 11);
        boolean andesite = Math.floorMod(x + z, 13) == 0;
        if (y < h - 3) {
            if (Math.floorMod(x + y * 3 + z * 7, 23) == 0) {
                return Blocks.AIR.defaultBlockState();
            }
            if (Math.floorMod(x * 5 + y + z * 3, 41) == 0) {
                return Blocks.LAVA.defaultBlockState();
            }
            return andesite ? Blocks.ANDESITE.defaultBlockState() : Blocks.STONE.defaultBlockState();
        }
        if (y < h) {
            return andesite || kind == 10 ? Blocks.ANDESITE.defaultBlockState() : Blocks.DIRT.defaultBlockState();
        }
        if (y == h) {
            return andesite ? Blocks.ANDESITE.defaultBlockState() : SURFACES[kind].defaultBlockState();
        }
        if (y <= 62) {
            return Blocks.WATER.defaultBlockState();
        }
        int decoration = Math.floorMod(x * 13 + z * 29, 19);
        int above = y - h;
        return switch (decoration) {
            case 0 -> above <= 4 ? Blocks.OAK_LOG.defaultBlockState() : above <= 6 ? Blocks.OAK_LEAVES.defaultBlockState() : Blocks.AIR.defaultBlockState();
            case 1 -> above == 1 ? Blocks.DANDELION.defaultBlockState() : Blocks.AIR.defaultBlockState();
            case 2 -> above == 1 ? Blocks.SNOW.defaultBlockState() : Blocks.AIR.defaultBlockState();
            case 3 -> above == 1 ? Blocks.STONE_SLAB.defaultBlockState() : Blocks.AIR.defaultBlockState();
            case 4 -> above <= 2 ? Blocks.BROWN_MUSHROOM_BLOCK.defaultBlockState() : Blocks.AIR.defaultBlockState();
            case 5 -> above == 1 ? Blocks.GLASS.defaultBlockState() : Blocks.AIR.defaultBlockState();
            default -> Blocks.AIR.defaultBlockState();
        };
    }

    static Holder<Biome> oldBiome(int quartX, int quartY, int quartZ) {
        String name = OLD_BIOMES[Math.floorMod(quartX * 3 + quartZ * 5 + quartY, OLD_BIOMES.length)];
        return biomes.getOrThrow(ResourceKey.create(Registries.BIOME, Identifier.withDefaultNamespace(name)));
    }

    static Optional<float[]> savedHeights(int x, int z) {
        if (x != -1 || z != 2) {
            return Optional.empty();
        }
        float[] heights = new float[16];
        for (int i = 0; i < 16; i++) {
            heights[i] = i % 3 == 0 ? Float.MAX_VALUE : 60.0F + i * 1.5F;
        }
        return Optional.of(heights);
    }

    static ProtoChunk oldChunk(int chunkX, int chunkZ) {
        BlendingData data = BlendingData.unpack(new BlendingData.Packed(0, 16, savedHeights(chunkX, chunkZ)));
        ProtoChunk chunk = new ProtoChunk(new ChunkPos(chunkX, chunkZ), UpgradeData.EMPTY, LevelHeightAccessor.create(MIN_Y, HEIGHT), containers, data);
        boolean empty = chunkX == 5 && chunkZ == 5;
        for (int y = 0; y < 256; y++) {
            LevelChunkSection section = chunk.getSection(chunk.getSectionIndex(y));
            for (int z = 0; z < 16; z++) {
                for (int x = 0; x < 16; x++) {
                    BlockState state = oldBlock(chunkX * 16 + x, y, chunkZ * 16 + z, empty);
                    if (!state.isAir()) {
                        section.setBlockState(x, y & 15, z, state);
                    }
                }
            }
        }
        chunk.fillBiomes((x, y, z) -> y >= 0 && y < 256 ? oldBiome(x >> 2, y >> 2, z >> 2) : biomes.getOrThrow(Biomes.PLAINS));
        if (Math.floorMod(chunkX * 3 + chunkZ, 4) != 0) {
            Heightmap.primeHeightmaps(chunk, EnumSet.of(Heightmap.Types.WORLD_SURFACE_WG));
        }
        chunk.setPersistedStatus(ChunkStatus.BIOMES);
        return chunk;
    }

    static ProtoChunk worldChunk(int x, int z) {
        return world.computeIfAbsent(key(x, z), unused -> isOld(x, z)
            ? oldChunk(x, z)
            : new ProtoChunk(new ChunkPos(x, z), UpgradeData.EMPTY, LevelHeightAccessor.create(MIN_Y, HEIGHT), containers, null));
    }

    static void setField(Object target, String name, Object value) throws Exception {
        Field field = target.getClass().getDeclaredField(name);
        field.setAccessible(true);
        field.set(target, value);
    }

    static WorldGenRegion region(ChunkAccess center) throws Exception {
        Field theUnsafe = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        theUnsafe.setAccessible(true);
        sun.misc.Unsafe unsafe = (sun.misc.Unsafe) theUnsafe.get(null);
        ChunkPos pos = center.getPos();
        StaticCache2D<ChunkAccess> cache = StaticCache2D.create(pos.x(), pos.z(), 8, (x, z) -> x == pos.x() && z == pos.z() ? center : worldChunk(x, z));
        WorldGenRegion region = (WorldGenRegion) unsafe.allocateInstance(WorldGenRegion.class);
        setField(region, "cache", cache);
        setField(region, "center", center);
        setField(region, "generatingStep", ChunkPyramid.GENERATION_PYRAMID.getStepTo(ChunkStatus.TERRAIN));
        return region;
    }

    static boolean oldChunkAround(int chunkX, int chunkZ) {
        for (int x = chunkX - RANGE; x <= chunkX + RANGE; x++) {
            for (int z = chunkZ - RANGE; z <= chunkZ + RANGE; z++) {
                if (isOld(x, z)) {
                    return true;
                }
            }
        }
        return false;
    }

    static Blender blender(ChunkAccess center) throws Exception {
        ChunkPos pos = center.getPos();
        if (!oldChunkAround(pos.x(), pos.z())) {
            return Blender.empty();
        }
        WorldGenRegion region = region(center);
        Long2ObjectOpenHashMap<BlendingData> heights = new Long2ObjectOpenHashMap<>();
        Long2ObjectOpenHashMap<BlendingData> densities = new Long2ObjectOpenHashMap<>();
        for (int dx = -RANGE; dx <= RANGE; dx++) {
            for (int dz = -RANGE; dz <= RANGE; dz++) {
                if (dx * dx + dz * dz <= (RANGE + 1) * (RANGE + 1)) {
                    BlendingData data = BlendingData.getOrUpdateBlendingData(region, pos.x() + dx, pos.z() + dz);
                    if (data != null) {
                        heights.put(key(pos.x() + dx, pos.z() + dz), data);
                        if (dx >= -1 && dx <= 1 && dz >= -1 && dz <= 1) {
                            densities.put(key(pos.x() + dx, pos.z() + dz), data);
                        }
                    }
                }
            }
        }
        CarvingMask.Filter filter = (CarvingMask.Filter) carvingFilter.invoke(null, region, center);
        return heights.isEmpty() && densities.isEmpty() && filter == null ? Blender.empty() : blenderConstructor.newInstance(heights, densities, filter);
    }

    static long fnv(long hash, long value) {
        return (hash ^ (value & 0xFFFFFFFFL)) * 0x100000001b3L;
    }

    static String biomeName(Holder<Biome> biome) {
        return biome.unwrapKey().orElseThrow().identifier().toString();
    }

    static void printOld() {
        for (int x = -6; x <= 5; x++) {
            for (int z = -6; z <= 8; z++) {
                if (!isOld(x, z)) {
                    continue;
                }
                BlendingData.Packed packed = worldChunk(x, z).getBlendingData().pack();
                StringBuilder line = new StringBuilder("old " + x + "," + z + " " + packed.minSection() + ".." + packed.maxSection());
                packed.heights().ifPresent(heights -> {
                    for (float height : heights) {
                        line.append(' ').append(Float.floatToRawIntBits(height));
                    }
                });
                out.println(line);
            }
        }
    }

    static void printBlender(String prefix, Blender blender, ChunkPos pos) {
        Blender.OutputBuffer buffer = blender.blendOffsetAndFactor(new DensityVolume(16, HEIGHT, 16, pos.getMinBlockX(), MIN_Y, pos.getMinBlockZ()));
        StringBuilder line = new StringBuilder(prefix + " offsets");
        for (int i = 0; i < buffer.alphas().length; i++) {
            line.append(' ').append(Float.floatToRawIntBits(buffer.alphas()[i])).append('/').append(Float.floatToRawIntBits(buffer.offsets()[i]));
        }
        out.println(line);
        for (int y = MIN_Y; y < MIN_Y + HEIGHT; y += 2) {
            long hash = 0xcbf29ce484222325L;
            for (int z = 0; z < 16; z++) {
                for (int x = 0; x < 16; x++) {
                    float noise = (Math.floorMod(x * 7 + y + z * 3, 11) - 5) * 0.1F;
                    hash = fnv(hash, Float.floatToRawIntBits(blender.blendDensity(pos.getMinBlockX() + x, y, pos.getMinBlockZ() + z, noise)));
                }
            }
            out.println(prefix + " density " + y + "=" + hash);
        }
        NoiseBiomeResolver resolver = blender.getBiomeResolver((x, y, z) -> null);
        for (int quartY = MIN_Y >> 2; quartY < (MIN_Y + HEIGHT) >> 2; quartY += 3) {
            StringBuilder biomesLine = new StringBuilder(prefix + " biomes " + quartY + "=");
            for (int quartZ = 0; quartZ < 4; quartZ++) {
                for (int quartX = 0; quartX < 4; quartX++) {
                    Holder<Biome> biome = resolver.getNoiseBiome((pos.x() << 2) + quartX, quartY, (pos.z() << 2) + quartZ);
                    biomesLine.append(biome == null ? "-" : biomeName(biome)).append(' ');
                }
            }
            out.println(biomesLine.toString().trim());
        }
        CarvingMask.Filter filter = blender.getCarvingFilter();
        if (filter == null) {
            out.println(prefix + " carving none");
            return;
        }
        for (int y = MIN_Y; y < MIN_Y + HEIGHT; y += 4) {
            long hash = 0xcbf29ce484222325L;
            for (int z = 0; z < 16; z++) {
                for (int x = 0; x < 16; x++) {
                    hash = fnv(hash, filter.test(pos.getMinBlockX() + x, y, pos.getMinBlockZ() + z) ? 1 : 0);
                }
            }
            out.println(prefix + " carving " + y + "=" + hash);
        }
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
            NoiseBiomeChunk noiseBiomes = chunk.getNoiseBiomeChunk();
            StringBuilder names = new StringBuilder();
            for (int y = 0; y < 4; y++) {
                for (int z = 0; z < 4; z++) {
                    for (int x = 0; x < 4; x++) {
                        int quartX = chunk.getPos().x() << 2 | x;
                        int quartZ = chunk.getPos().z() << 2 | z;
                        names.append(biomeName(noiseBiomes.getNoiseBiome(quartX, (sectionY << 2) + y, quartZ))).append(' ');
                    }
                }
            }
            List<String> blockBiomes = new ArrayList<>();
            for (int y = 0; y < 16; y++) {
                for (int z = 0; z < 16; z++) {
                    for (int x = 0; x < 16; x++) {
                        blockBiomes.add(biomeName(section.getBiome(x, y, z)));
                    }
                }
            }
            ShortList marks = post[index];
            long postHash = 0xcbf29ce484222325L;
            int count = 0;
            if (marks != null) {
                for (int i = 0; i < marks.size(); i++) {
                    postHash = fnv(postHash, marks.getShort(i));
                }
                count = marks.size();
            }
            out.println(prefix + " section " + sectionY + " blocks=" + hash + " post=" + count + ":" + postHash);
            out.println(prefix + " section " + sectionY + " noise_biomes=" + names.toString().trim());
            out.println(prefix + " section " + sectionY + " biomes=" + ChunkParity.runLength(blockBiomes));
        }
        for (Heightmap.Types type : new Heightmap.Types[] {
            Heightmap.Types.WORLD_SURFACE_WG, Heightmap.Types.OCEAN_FLOOR_WG, Heightmap.Types.WORLD_SURFACE,
            Heightmap.Types.OCEAN_FLOOR, Heightmap.Types.MOTION_BLOCKING, Heightmap.Types.MOTION_BLOCKING_NO_LEAVES
        }) {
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
            for (int y = MIN_Y; y < MIN_Y + HEIGHT; y++) {
                line.append(Block.BLOCK_STATE_REGISTRY.getId(chunk.getBlockState(new BlockPos(column[0], y, column[1])))).append(y == MIN_Y + HEIGHT - 1 ? "" : ",");
            }
            out.println(line);
        }
    }

    static void terrain(long seed, RandomState state, NoiseBasedChunkGenerator generator, NoiseGeneratorSettings settings, int[] target) throws Exception {
        String prefix = seed + " " + target[0] + "," + target[1];
        ProtoChunk[] chunks = new ProtoChunk[9];
        Blender center = null;
        for (int i = 0; i < 9; i++) {
            ChunkPos pos = new ChunkPos(target[0] + i % 3 - 1, target[1] + i / 3 - 1);
            if (isOld(pos.x(), pos.z())) {
                chunks[i] = worldChunk(pos.x(), pos.z());
                continue;
            }
            chunks[i] = new ProtoChunk(pos, UpgradeData.EMPTY, LevelHeightAccessor.create(MIN_Y, HEIGHT), containers, null);
            Blender blender = blender(chunks[i]);
            doCreateNoiseBiomes.invoke(generator, blender, state, chunks[i], containers);
            chunks[i].setPersistedStatus(ChunkStatus.NOISE_BIOMES);
            if (i == 4) {
                center = blender;
            }
        }
        ProtoChunk chunk = chunks[4];
        printBlender(prefix, center, chunk.getPos());
        ChunkParity.upscale(seed, chunks);
        NoiseSettings noise = settings.noiseSettings().clampToHeightAccessor(chunk.getHeightAccessorForGeneration());
        Set<Holder<Biome>> possible = chunk.collectBiomesInPalette(new HashSet<>());
        buildTerrain.invoke(generator, chunk, center, state, ChunkParity.NO_STRUCTURES, region(chunk), possible, noise);
        Heightmap.primeHeightmaps(chunk, ChunkStatus.FINAL_HEIGHTMAPS);
        Heightmap.copyHeightmap(chunk, Heightmap.Types.WORLD_SURFACE, Heightmap.Types.WORLD_SURFACE_WG);
        Heightmap.copyHeightmap(chunk, Heightmap.Types.OCEAN_FLOOR, Heightmap.Types.OCEAN_FLOOR_WG);
        print(prefix, chunk);
    }

    static IdMap<Holder<Biome>> biomeIds() {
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

    @SuppressWarnings("unchecked")
    static HolderLookup.Provider setup() throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        out = new PrintStream(new BufferedOutputStream(System.out, 1 << 16), false);
        SURFACES = surfaces();
        doCreateNoiseBiomes = ChunkGenerator.class.getDeclaredMethod(
            "doCreateNoiseBiomes", Blender.class, RandomState.class, ProtoChunk.class, PalettedContainerFactory.class
        );
        doCreateNoiseBiomes.setAccessible(true);
        buildTerrain = NoiseBasedChunkGenerator.class.getDeclaredMethod(
            "buildTerrain", ChunkAccess.class, Blender.class, RandomState.class, StructureManager.class, WorldGenRegion.class, Set.class, NoiseSettings.class
        );
        buildTerrain.setAccessible(true);
        carvingFilter = Blender.class.getDeclaredMethod("createAroundOldChunksCarvingMaskFilter", WorldGenLevel.class, ChunkAccess.class);
        carvingFilter.setAccessible(true);
        blenderConstructor = Blender.class.getDeclaredConstructor(Long2ObjectOpenHashMap.class, Long2ObjectOpenHashMap.class, CarvingMask.Filter.class);
        blenderConstructor.setAccessible(true);
        MultiPackResourceManager resources = new MultiPackResourceManager(PackType.SERVER_DATA, List.of(ServerPacksSource.createVanillaPackSource().fullResources()));
        TagLoader.loadTagsForExistingRegistries(resources, new RegistryAccess.ImmutableRegistryAccess(List.<Registry<?>>of(BuiltInRegistries.BLOCK))).forEach(Registry.PendingTags::apply);
        HolderLookup.Provider lookup = VanillaRegistries.createWorldLookup();
        biomes = lookup.lookupOrThrow(Registries.BIOME);
        IdMap<Holder<Biome>> ids = biomeIds();
        containers = new PalettedContainerFactory(
            Strategy.createForBlockStates(Block.BLOCK_STATE_REGISTRY), Blocks.AIR.defaultBlockState(), null,
            biomes.getOrThrow(Biomes.PLAINS), Strategy.createForNoiseBiomes(ids), null, Strategy.createForBiomes(ids), null
        );
        ChunkParity.containers = containers;
        return lookup;
    }

    public static void main(String[] args) throws Exception {
        HolderLookup.Provider lookup = setup();
        HolderGetter<NormalNoise> noises = lookup.lookupOrThrow(Registries.NOISE);
        Holder<NoiseGeneratorSettings> settings = lookup.lookupOrThrow(Registries.NOISE_SETTINGS).getOrThrow(NoiseGeneratorSettings.OVERWORLD);
        HolderGetter<MultiNoiseBiomeSourceParameterList> presets = lookup.lookupOrThrow(Registries.MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST);
        NoiseBasedChunkGenerator generator = new NoiseBasedChunkGenerator(
            MultiNoiseBiomeSource.createFromPreset(presets.getOrThrow(MultiNoiseBiomeSourceParameterLists.OVERWORLD)), settings
        );
        for (long seed : SEEDS) {
            RandomState state = RandomState.createForTesting(noises, seed, settings.value());
            for (int[] target : TARGETS) {
                terrain(seed, state, generator, settings.value(), target);
            }
        }
        printOld();
        out.flush();
    }
}
