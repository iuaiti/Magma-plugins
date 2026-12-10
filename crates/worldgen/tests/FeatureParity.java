import it.unimi.dsi.fastutil.ints.IntArraySet;
import it.unimi.dsi.fastutil.ints.IntSet;
import it.unimi.dsi.fastutil.objects.ObjectArraySet;
import it.unimi.dsi.fastutil.shorts.ShortList;
import java.lang.reflect.Field;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.EnumSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.atomic.AtomicLong;
import java.util.function.Supplier;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.IdMap;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.HolderSet;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.SectionPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.level.ServerChunkCache;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.WorldGenRegion;
import net.minecraft.network.chat.Component;
import net.minecraft.server.packs.PackLocationInfo;
import net.minecraft.server.packs.PackResources;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.PathPackResources;
import net.minecraft.server.packs.repository.PackSource;
import net.minecraft.world.level.biome.FixedBiomeSource;
import net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import java.nio.file.Path;
import java.util.Optional;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.server.RegistryLayer;
import net.minecraft.tags.TagLoader;
import net.minecraft.world.level.biome.Biomes;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.Strategy;
import net.minecraft.util.StaticCache2D;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.RandomizableContainer;
import net.minecraft.world.level.BaseSpawner;
import net.minecraft.world.level.SpawnData;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.BiomeManager;
import net.minecraft.world.level.biome.FeatureSorter;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.entity.BeehiveBlockEntity;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.entity.TheEndGatewayBlockEntity;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.ListTag;
import net.minecraft.world.level.block.entity.SpawnerBlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.ChunkGenerator;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.chunk.UpgradeData;
import net.minecraft.world.level.chunk.status.ChunkPyramid;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.dimension.BuiltinDimensionTypes;
import net.minecraft.world.level.dimension.DimensionType;
import net.minecraft.world.level.levelgen.GenerationStep;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.levelgen.NoiseChunk;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.RandomSupport;
import net.minecraft.world.level.levelgen.WorldgenRandom;
import net.minecraft.world.level.levelgen.XoroshiroRandomSource;
import net.minecraft.world.level.levelgen.placement.FeaturePlacer;
import net.minecraft.world.level.levelgen.placement.PlacedFeature;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.LightLayer;
import net.minecraft.world.level.chunk.DataLayer;
import net.minecraft.world.level.chunk.LightChunk;
import net.minecraft.world.level.chunk.LightChunkGetter;
import net.minecraft.world.level.lighting.LayerLightEventListener;
import net.minecraft.world.level.lighting.LevelLightEngine;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.storage.LevelData;
import net.minecraft.world.level.levelgen.synth.NormalNoise;
import net.minecraft.world.ticks.ProtoChunkTicks;
import net.minecraft.world.ticks.SavedTick;
import net.minecraft.world.ticks.WorldGenTickAccess;
import sun.misc.Unsafe;

public class FeatureParity {
    static final String[] DIMENSIONS = {"overworld", "nether", "end"};
    static final int[][] DECORATION_CHUNKS = {{-65, -100}, {-86, -86}, {26, -86}, {-79, -100}, {-37, -93}, {-37, 19}, {-65, -51}, {33, -30}};
    static final int[][] TREE_CHUNKS = {{162, -204}, {-144, -186}, {-192, -150}, {-36, -138}, {144, -228}, {138, -210}, {162, -84}, {-72, -234}, {210, -114}, {186, 66}, {24, 192}, {-78, -198}, {-96, -102}, {216, -54}, {174, -216}, {-126, -204}, {180, -228}, {180, -234}, {168, -240}, {174, -240}, {168, -222}, {174, -222}, {-210, -156}, {-234, -240}};
    static final int[][] CAVE_CHUNKS = {{-72, -240}, {-66, -240}, {54, -240}, {48, -240}, {-132, -234}, {18, -234}, {168, -210}};
    static final int[][] OCEAN_CHUNKS = {{60, -228}, {66, -228}, {234, -90}, {228, -84}, {234, -84}, {216, -84}, {-210, 102}, {-198, 114}};
    static final int[][] TEMPLATE_CHUNKS = {{23, -17}, {25, -18}, {-26, 65}, {-78, 22}, {-82, 51}, {-80, 25}, {-85, 16}, {-39, -154}, {108, -157}};
    static final int[][] NETHER_CHUNKS = {{-228, -240}, {-216, -240}, {-204, -240}, {-174, -240}, {-198, -240}, {-222, -240}};
    static final int[][] END_CHUNKS = {{2, 0}, {-3, 0}, {6, 0}, {0, 2}};
    static final Heightmap.Types[] HEIGHTMAPS = {
        Heightmap.Types.WORLD_SURFACE_WG, Heightmap.Types.WORLD_SURFACE, Heightmap.Types.OCEAN_FLOOR_WG,
        Heightmap.Types.OCEAN_FLOOR, Heightmap.Types.MOTION_BLOCKING, Heightmap.Types.MOTION_BLOCKING_NO_LEAVES
    };
    static Unsafe unsafe;
    static Field featuresPerStep;
    static Field nextSpawnData;
    static Field storedBees;
    static Field gatewayExit;
    static Field gatewayExact;
    static Field beeTicks;
    static final long PACK_SEED = 0L;
    static final int[][] PACK_CHUNKS = {{0, 0}, {7, -3}};
    static HolderLookup.Provider lookup;
    static Registry<PlacedFeature> placedFeatures;
    static net.minecraft.server.MinecraftServer server;

    static class ShellChunkCache extends ServerChunkCache {
        ChunkGenerator generator;
        RandomState state;

        ShellChunkCache() {
            super(null, null, null, null, null, null, 0, 0, false, null);
        }

        @Override
        public ChunkGenerator getGenerator() {
            return this.generator;
        }

        @Override
        public RandomState randomState() {
            return this.state;
        }
    }

    static class ShellLevel extends ServerLevel {
        ShellChunkCache chunks;
        DimensionType type;
        BiomeManager uncachedBiomes;

        @Override
        public RegistryAccess registryAccess() {
            return (RegistryAccess) lookup;
        }

        @Override
        public net.minecraft.world.flag.FeatureFlagSet enabledFeatures() {
            return net.minecraft.world.flag.FeatureFlags.DEFAULT_FLAGS;
        }

        @Override
        public int getNextEntityId() {
            return 1;
        }

        @Override
        public DimensionType dimensionType() {
            return this.type;
        }

        ShellLevel() {
            super(null, null, null, null, null, null, null, false);
        }

        @Override
        public ServerChunkCache getChunkSource() {
            return this.chunks;
        }

        @Override
        public net.minecraft.server.MinecraftServer getServer() {
            return server;
        }

        @Override
        public void updatePOIOnBlockStateChange(final BlockPos pos, final BlockState oldState, final BlockState newState) {
        }

        @Override
        public LevelLightEngine getLightEngine() {
            return UNLIT;
        }

        @Override
        public int getSeaLevel() {
            return this.chunks.generator.getSeaLevel();
        }

        @Override
        public Holder<Biome> getUncachedBiome(final int x, final int y, final int z) {
            return this.uncachedBiomes.getBiome(x, y, z);
        }
    }

    static final LayerLightEventListener UNLIT_SKY = new LayerLightEventListener() {
        public DataLayer getDataLayerData(final SectionPos pos) {
            return null;
        }

        public int getLightValue(final BlockPos pos) {
            return 15;
        }

        public void checkBlock(final BlockPos pos) {
        }

        public boolean hasLightWork() {
            return false;
        }

        public int runLightUpdates() {
            return 0;
        }

        public void updateSectionStatus(final SectionPos pos, final boolean sectionEmpty) {
        }

        public void setLightEnabled(final ChunkPos pos, final boolean enable) {
        }

        public void propagateLightSources(final ChunkPos pos) {
        }
    };

    static final LevelLightEngine UNLIT = new LevelLightEngine(new LightChunkGetter() {
        public LightChunk getChunkForLighting(final int x, final int z) {
            return null;
        }

        public BlockGetter getLevel() {
            return null;
        }
    }, false, false) {
        @Override
        public LayerLightEventListener getLayerListener(final LightLayer layer) {
            return layer == LightLayer.SKY ? UNLIT_SKY : LayerLightEventListener.DummyLightLayerEventListener.INSTANCE;
        }

        @Override
        public int getRawBrightness(final BlockPos pos, final int skyDampen) {
            return Math.max(0, 15 - skyDampen);
        }
    };

    static void set(Object target, String name, Object value) throws Exception {
        Field field = target.getClass().getDeclaredField(name);
        field.setAccessible(true);
        field.set(target, value);
    }

    static DimensionType dimensionType(String name) {
        ResourceKey<DimensionType> key = switch (name) {
            case "nether" -> BuiltinDimensionTypes.NETHER;
            case "end" -> BuiltinDimensionTypes.END;
            default -> BuiltinDimensionTypes.OVERWORLD;
        };
        return lookup.lookupOrThrow(Registries.DIMENSION_TYPE).getOrThrow(key).value();
    }

    static ProtoChunk[] terrain(long seed, RandomState state, ChunkParity.Generator generator, int chunkX, int chunkZ) throws Exception {
        ProtoChunk[] biomes = new ProtoChunk[25];
        for (int i = 0; i < 25; i++) {
            ChunkPos pos = new ChunkPos(chunkX + i % 5 - 2, chunkZ + i / 5 - 2);
            biomes[i] = new ProtoChunk(pos, UpgradeData.EMPTY, LevelHeightAccessor.create(generator.minY(), generator.height()), ChunkParity.containers, null);
            ChunkParity.doCreateNoiseBiomes.invoke(generator.generator(), net.minecraft.world.level.levelgen.blending.Blender.empty(), state, biomes[i], ChunkParity.containers);
            biomes[i].setPersistedStatus(ChunkStatus.NOISE_BIOMES);
        }
        ProtoChunk[] region = new ProtoChunk[9];
        for (int j = 0; j < 9; j++) {
            int dx = j % 3;
            int dz = j / 3;
            ProtoChunk[] around = new ProtoChunk[9];
            for (int k = 0; k < 9; k++) {
                around[k] = biomes[(dz + k / 3) * 5 + dx + k % 3];
            }
            ProtoChunk center = around[4];
            ChunkParity.upscale(seed, around);
            ChunkParity.terrain(state, generator, center);
            region[j] = center;
        }
        return region;
    }

    static WorldGenRegion worldGenRegion(long seed, String name, RandomState state, ChunkParity.Generator generator, ProtoChunk[] chunks) throws Exception {
        ShellChunkCache chunkCache = (ShellChunkCache) unsafe.allocateInstance(ShellChunkCache.class);
        chunkCache.generator = generator.generator();
        chunkCache.state = state;
        ShellLevel level = (ShellLevel) unsafe.allocateInstance(ShellLevel.class);
        level.chunks = chunkCache;
        level.type = dimensionType(name);
        level.uncachedBiomes = new BiomeManager(generator.generator().getBiomeSource().createUncachedResolver(state), BiomeManager.obfuscateSeed(seed));
        ChunkPos centerPos = chunks[4].getPos();
        LevelHeightAccessor height = LevelHeightAccessor.create(generator.minY(), generator.height());
        StaticCache2D<ChunkAccess> cache = StaticCache2D.create(centerPos.x(), centerPos.z(), 8, (x, z) -> {
            int dx = x - centerPos.x() + 1;
            int dz = z - centerPos.z() + 1;
            if (dx >= 0 && dx < 3 && dz >= 0 && dz < 3) {
                return chunks[dz * 3 + dx];
            }
            ProtoChunk empty = new ProtoChunk(new ChunkPos(x, z), UpgradeData.EMPTY, height, ChunkParity.containers, null);
            empty.setPersistedStatus(ChunkStatus.STRUCTURE_STARTS);
            return empty;
        });
        WorldGenRegion region = (WorldGenRegion) unsafe.allocateInstance(WorldGenRegion.class);
        set(region, "cache", cache);
        set(region, "center", chunks[4]);
        set(region, "level", level);
        set(region, "seed", seed);
        set(region, "levelData", java.lang.reflect.Proxy.newProxyInstance(
            LevelData.class.getClassLoader(), new Class<?>[] {LevelData.class}, (proxy, method, arguments) -> {
                Class<?> type = method.getReturnType();
                if (type == long.class) {
                    return 0L;
                }
                if (type == int.class) {
                    return 0;
                }
                return type == boolean.class ? false : null;
            }));
        set(region, "random", state.getOrCreateRandomFactory(Identifier.withDefaultNamespace("worldgen_region_random")).at(centerPos.getWorldPosition()));
        set(region, "dimensionType", dimensionType(name));
        set(region, "blockTicks", new WorldGenTickAccess<Block>(pos -> region.getChunk(pos).getBlockTicks()));
        set(region, "fluidTicks", new WorldGenTickAccess<Fluid>(pos -> region.getChunk(pos).getFluidTicks()));
        set(region, "generatingStep", ChunkPyramid.GENERATION_PYRAMID.getStepTo(ChunkStatus.FEATURES));
        set(region, "subTickCount", new AtomicLong());
        set(region, "centerChunkX", centerPos.x());
        set(region, "centerChunkZ", centerPos.z());
        set(region, "writeRadius", 1);
        set(region, "environmentAttributes", net.minecraft.world.attribute.EnvironmentAttributeSystem.builder().addStaticLayers(region).build());
        return region;
    }

    static long blocks(ProtoChunk[] chunks) {
        long hash = 0xcbf29ce484222325L;
        for (ProtoChunk chunk : chunks) {
            for (LevelChunkSection section : chunk.getSections()) {
                if (section.hasOnlyAir()) {
                    continue;
                }
                for (int y = 0; y < 16; y++) {
                    for (int z = 0; z < 16; z++) {
                        for (int x = 0; x < 16; x++) {
                            hash = ChunkParity.fnv(hash, Block.BLOCK_STATE_REGISTRY.getId(section.getBlockState(x, y, z)));
                        }
                    }
                }
            }
        }
        return hash;
    }

    static void decorate(ChunkGenerator generator, WorldGenRegion region, ChunkAccess chunk) throws Exception {
        decorate(generator, region, chunk, null, null);
    }

    @SuppressWarnings("unchecked")
    static void decorate(ChunkGenerator generator, WorldGenRegion region, ChunkAccess chunk, String trace, ProtoChunk[] traced) throws Exception {
        List<FeatureSorter.StepFeatureData> featureList = ((Supplier<List<FeatureSorter.StepFeatureData>>) featuresPerStep.get(generator)).get();
        SectionPos sectionPos = SectionPos.of(chunk.getPos(), region.getMinSectionY());
        BlockPos origin = sectionPos.origin();
        WorldgenRandom random = new WorldgenRandom(new XoroshiroRandomSource(RandomSupport.generateUniqueSeed()));
        long decorationSeed = random.setDecorationSeed(region.getSeed(), origin.getX(), origin.getZ());
        Set<Holder<Biome>> possibleBiomes = new ObjectArraySet<>();
        ChunkPos.rangeClosed(sectionPos.chunk(), 1).forEach(chunkPos -> region.getChunk(chunkPos.x(), chunkPos.z()).collectBiomesInPalette(possibleBiomes));
        possibleBiomes.retainAll(generator.getBiomeSource().possibleBiomes());
        int featureStepCount = featureList.size();
        FeaturePlacer placer = new FeaturePlacer(region, generator);
        int generationSteps = Math.max(GenerationStep.Decoration.values().length, featureStepCount);
        for (int stepIndex = 0; stepIndex < generationSteps; stepIndex++) {
            if (stepIndex >= featureStepCount) {
                continue;
            }
            IntSet possibleFeaturesThisStep = new IntArraySet();
            FeatureSorter.StepFeatureData stepFeatureData = featureList.get(stepIndex);
            for (Holder<Biome> biome : possibleBiomes) {
                List<HolderSet<PlacedFeature>> featuresInBiome = generator.getBiomeGenerationSettings(biome).features();
                if (stepIndex < featuresInBiome.size()) {
                    featuresInBiome.get(stepIndex).stream()
                        .map(Holder::value)
                        .forEach(feature -> possibleFeaturesThisStep.add(stepFeatureData.indexMapping().applyAsInt(feature)));
                }
            }
            int[] indexArray = possibleFeaturesThisStep.toIntArray();
            Arrays.sort(indexArray);
            for (int globalIndexOfFeature : indexArray) {
                PlacedFeature feature = stepFeatureData.features().get(globalIndexOfFeature);
                random.setFeatureSeed(decorationSeed, globalIndexOfFeature, stepIndex);
                placer.placeWithBiomeCheck(feature, random, origin);
                if (trace != null) {
                    Identifier id = placedFeatures.getKey(feature);
                    ChunkParity.out.println(trace + " feature " + stepIndex + " " + (id == null ? "inline" : id.toString()) + " " + blocks(traced));
                }
            }
        }
    }

    static String position(BlockPos pos) {
        return pos.getX() + "," + pos.getY() + "," + pos.getZ();
    }

    static <T> void printTicks(String prefix, String kind, ProtoChunkTicks<T> ticks, Registry<T> registry) {
        for (SavedTick<T> tick : ticks.scheduledTicks()) {
            ChunkParity.out.println(prefix + " tick " + kind + " " + registry.getKey(tick.type()) + " " + position(tick.pos()) + " " + tick.delay() + " " + tick.priority().getValue());
        }
    }

    static String describe(BlockEntity entity) {
        if (entity == null) {
            return "pending";
        }
        StringBuilder line = new StringBuilder(BuiltInRegistries.BLOCK_ENTITY_TYPE.getKey(entity.getType()).toString());
        if (entity instanceof RandomizableContainer container && container.getLootTable() != null) {
            line.append(" loot=").append(container.getLootTable().identifier()).append(':').append(container.getLootTableSeed());
        }
        if (entity instanceof BeehiveBlockEntity hive) {
            try {
                List<String> bees = new ArrayList<>();
                for (Object bee : (List<?>) storedBees.get(hive)) {
                    bees.add(String.valueOf(beeTicks.get(bee)));
                }
                line.append(" bees=").append(String.join(",", bees));
            } catch (IllegalAccessException error) {
                throw new IllegalStateException(error);
            }
        }
        if (entity instanceof TheEndGatewayBlockEntity gateway) {
            try {
                BlockPos exit = (BlockPos) gatewayExit.get(gateway);
                if (exit != null) {
                    line.append(" exit=").append(position(exit)).append(" exact=").append(gatewayExact.get(gateway));
                }
            } catch (IllegalAccessException error) {
                throw new IllegalStateException(error);
            }
        }
        if (entity instanceof SpawnerBlockEntity spawner) {
            try {
                SpawnData data = (SpawnData) nextSpawnData.get(spawner.getSpawner());
                if (data != null) {
                    line.append(" entity=").append(data.entityToSpawn().getStringOr("id", ""));
                }
            } catch (IllegalAccessException error) {
                throw new IllegalStateException(error);
            }
        }
        return line.toString();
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
                        hash = ChunkParity.fnv(hash, Block.BLOCK_STATE_REGISTRY.getId(section.getBlockState(x, y, z)));
                    }
                }
            }
            ChunkParity.out.println(prefix + " section " + sectionY + " blocks=" + hash);
            ShortList marks = post[index];
            long postHash = 0xcbf29ce484222325L;
            int count = 0;
            if (marks != null) {
                for (int i = 0; i < marks.size(); i++) {
                    postHash = ChunkParity.fnv(postHash, marks.getShort(i));
                }
                count = marks.size();
            }
            ChunkParity.out.println(prefix + " section " + sectionY + " post=" + count + ":" + postHash);
        }
        for (Heightmap.Types type : HEIGHTMAPS) {
            Heightmap heightmap = chunk.getOrCreateHeightmapUnprimed(type);
            StringBuilder line = new StringBuilder(prefix + " heightmap " + type.getSerializationKey() + "=");
            for (int z = 0; z < 16; z++) {
                for (int x = 0; x < 16; x++) {
                    line.append(heightmap.getFirstAvailable(x, z)).append(x == 15 && z == 15 ? "" : ",");
                }
            }
            ChunkParity.out.println(line);
        }
        List<BlockPos> entities = new ArrayList<>(chunk.getBlockEntitiesPos());
        entities.sort(BlockPos::compareTo);
        for (BlockPos pos : entities) {
            ChunkParity.out.println(prefix + " block_entity " + position(pos) + " " + describe(chunk.getBlockEntity(pos)));
        }
        for (CompoundTag tag : chunk.getEntities()) {
            ListTag pos = tag.getListOrEmpty("Pos");
            ListTag rotation = tag.getListOrEmpty("Rotation");
            ChunkParity.out.println(prefix + " entity " + tag.getStringOr("id", "") + " "
                + Double.doubleToLongBits(pos.getDoubleOr(0, 0)) + "," + Double.doubleToLongBits(pos.getDoubleOr(1, 0)) + "," + Double.doubleToLongBits(pos.getDoubleOr(2, 0)) + " "
                + Float.floatToIntBits(rotation.getFloatOr(0, 0)) + "," + Float.floatToIntBits(rotation.getFloatOr(1, 0)));
        }
        printTicks(prefix, "block", (ProtoChunkTicks<Block>) chunk.getBlockTicks(), BuiltInRegistries.BLOCK);
        printTicks(prefix, "fluid", (ProtoChunkTicks<Fluid>) chunk.getFluidTicks(), BuiltInRegistries.FLUID);
    }

    public static void main(String[] args) throws Exception {
        try {
            setup(args.length > 0 ? args[0] : null);
            if (args.length > 0) {
                runPack(Arrays.copyOfRange(args, 1, args.length));
            } else {
                run();
            }
            ChunkParity.out.flush();
        } catch (Throwable error) {
            for (Throwable cause = error; cause != null; cause = cause.getCause()) {
                System.err.println("failure " + cause.getClass().getName());
                for (StackTraceElement element : cause.getStackTrace()) {
                    System.err.println("failure   at " + element);
                }
            }
            throw error;
        }
    }

    static HolderLookup.Provider serverRegistries(String pack) {
        List<PackResources> packs = new ArrayList<>(List.of(ServerPacksSource.createVanillaPackSource().fullResources()));
        if (pack != null) {
            PackLocationInfo info = new PackLocationInfo("custom", Component.literal("custom"), PackSource.DEFAULT, Optional.empty());
            packs.add(new PathPackResources(info, Path.of(pack)));
        }
        MultiPackResourceManager resources = new MultiPackResourceManager(PackType.SERVER_DATA, packs);
        LayeredRegistryAccess<RegistryLayer> layers = RegistryLayer.createRegistryAccess();
        List<Registry.PendingTags<?>> staticTags = TagLoader.loadTagsForExistingRegistries(resources, layers.getLayer(RegistryLayer.STATIC));
        List<HolderLookup.RegistryLookup<?>> lookups = TagLoader.buildUpdatedLookups(layers.getAccessForLoading(RegistryLayer.WORLD), staticTags);
        RegistryAccess.Frozen world = RegistryDataLoader.load(resources, lookups, RegistryDataLoader.WORLD_REGISTRIES, Runnable::run).join();
        staticTags.forEach(Registry.PendingTags::apply);
        if (pack != null) {
            TagLoader.loadTagsForExistingRegistries(resources, world).forEach(Registry.PendingTags::apply);
        }
        HolderLookup.Provider provider = layers.replaceFrom(RegistryLayer.WORLD, world).compositeAccess();
        try {
            server = (net.minecraft.server.MinecraftServer) unsafe.allocateInstance(net.minecraft.server.dedicated.DedicatedServer.class);
            net.minecraft.world.level.storage.LevelStorageSource.LevelStorageAccess storage = net.minecraft.world.level.storage.LevelStorageSource
                .createDefault(java.nio.file.Files.createTempDirectory("feature-parity"))
                .createAccess("world");
            Field templates = net.minecraft.server.MinecraftServer.class.getDeclaredField("structureTemplateManager");
            templates.setAccessible(true);
            templates.set(server, new net.minecraft.world.level.levelgen.structure.templatesystem.StructureTemplateManager(
                resources, storage, net.minecraft.util.datafix.DataFixers.getDataFixer(), provider.lookupOrThrow(Registries.BLOCK)
            ));
        } catch (Exception error) {
            throw new IllegalStateException("cannot build the shell server", error);
        }
        return provider;
    }

    static void setup(String pack) throws Exception {
        ChunkParity.setup();
        Field theUnsafe = Unsafe.class.getDeclaredField("theUnsafe");
        theUnsafe.setAccessible(true);
        unsafe = (Unsafe) theUnsafe.get(null);
        lookup = serverRegistries(pack);
        placedFeatures = ((RegistryAccess) lookup).lookupOrThrow(Registries.PLACED_FEATURE);
        HolderLookup.RegistryLookup<Biome> biomes = lookup.lookupOrThrow(Registries.BIOME);
        IdMap<Holder<Biome>> ids = ChunkParity.biomeIds(biomes);
        ChunkParity.containers = new PalettedContainerFactory(
            Strategy.createForBlockStates(Block.BLOCK_STATE_REGISTRY), Blocks.AIR.defaultBlockState(), null,
            biomes.getOrThrow(Biomes.PLAINS), Strategy.createForNoiseBiomes(ids), null, Strategy.createForBiomes(ids), null
        );
        featuresPerStep = ChunkGenerator.class.getDeclaredField("featuresPerStep");
        featuresPerStep.setAccessible(true);
        nextSpawnData = BaseSpawner.class.getDeclaredField("nextSpawnData");
        nextSpawnData.setAccessible(true);
        gatewayExit = TheEndGatewayBlockEntity.class.getDeclaredField("exitPortal");
        gatewayExit.setAccessible(true);
        gatewayExact = TheEndGatewayBlockEntity.class.getDeclaredField("exactTeleport");
        gatewayExact.setAccessible(true);
        storedBees = BeehiveBlockEntity.class.getDeclaredField("stored");
        storedBees.setAccessible(true);
        beeTicks = Class.forName("net.minecraft.world.level.block.entity.BeehiveBlockEntity$BeeData").getDeclaredField("ticksInHive");
        beeTicks.setAccessible(true);
    }

    static void runPack(String[] biomeNames) throws Exception {
        HolderLookup.RegistryLookup<NormalNoise> noises = lookup.lookupOrThrow(Registries.NOISE);
        HolderLookup.RegistryLookup<Biome> biomes = lookup.lookupOrThrow(Registries.BIOME);
        Holder<NoiseGeneratorSettings> settings = lookup.lookupOrThrow(Registries.NOISE_SETTINGS).getOrThrow(NoiseGeneratorSettings.OVERWORLD);
        int[] dimension = ChunkParity.dimension("overworld");
        for (String biomeName : biomeNames) {
            Holder<Biome> biome = biomes.getOrThrow(ResourceKey.create(Registries.BIOME, Identifier.parse(biomeName)));
            ChunkParity.Generator generator = new ChunkParity.Generator(new NoiseBasedChunkGenerator(new FixedBiomeSource(biome), settings), settings.value(), dimension[0], dimension[1]);
            RandomState state = RandomState.createForTesting(noises, PACK_SEED, generator.settings());
            ChunkParity.carverChunks.clear();
            for (int[] pos : PACK_CHUNKS) {
                String prefix = biomeName + " " + pos[0] + "," + pos[1];
                ProtoChunk[] chunks = terrain(PACK_SEED, state, generator, pos[0], pos[1]);
                WorldGenRegion region = worldGenRegion(PACK_SEED, "overworld", state, generator, chunks);
                ChunkParity.out.println(prefix + " terrain " + blocks(chunks));
                decorate(generator.generator(), region, chunks[4], prefix, chunks);
                for (int i = 0; i < 9; i++) {
                    print(prefix + " " + (i % 3 - 1) + "," + (i / 3 - 1), chunks[i]);
                }
            }
        }
    }

    static void run() throws Exception {
        HolderLookup.RegistryLookup<NormalNoise> noises = lookup.lookupOrThrow(Registries.NOISE);
        for (long seed : ChunkParity.SEEDS) {
            for (String name : DIMENSIONS) {
                ChunkParity.Generator generator = ChunkParity.generator(lookup, name);
                RandomState state = RandomState.createForTesting(noises, seed, generator.settings());
                ChunkParity.carverChunks.clear();
                List<int[]> positions = new ArrayList<>(List.of(ChunkParity.CHUNKS));
                positions.add(new int[] {(int) Math.floorMod(seed * 31L, 41L) - 20, (int) Math.floorMod(seed * 17L, 37L) - 18});
                if (seed == 0L && name.equals("end")) {
                    positions.addAll(List.of(END_CHUNKS));
                }
                if (seed == 0L && name.equals("nether")) {
                    positions.addAll(List.of(NETHER_CHUNKS));
                }
                if (seed == 0L && name.equals("overworld")) {
                    positions.addAll(List.of(ChunkParity.FEATURE_CHUNKS));
                    positions.addAll(List.of(DECORATION_CHUNKS));
                    positions.addAll(List.of(TREE_CHUNKS));
                    positions.addAll(List.of(CAVE_CHUNKS));
                    positions.addAll(List.of(OCEAN_CHUNKS));
                    positions.addAll(List.of(TEMPLATE_CHUNKS));
                }
                for (int[] pos : positions) {
                    ProtoChunk[] chunks = terrain(seed, state, generator, pos[0], pos[1]);
                    WorldGenRegion region = worldGenRegion(seed, name, state, generator, chunks);
                    decorate(generator.generator(), region, chunks[4]);
                    for (int i = 0; i < 9; i++) {
                        print(seed + " " + name + " " + pos[0] + "," + pos[1] + " " + (i % 3 - 1) + "," + (i / 3 - 1), chunks[i]);
                    }
                }
            }
        }
    }
}
