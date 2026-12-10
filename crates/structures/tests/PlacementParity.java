import it.unimi.dsi.fastutil.ints.IntArraySet;
import it.unimi.dsi.fastutil.ints.IntSet;
import it.unimi.dsi.fastutil.objects.ObjectArraySet;
import it.unimi.dsi.fastutil.shorts.ShortList;
import com.mojang.datafixers.util.Pair;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.lang.reflect.Field;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Supplier;
import java.util.stream.Collectors;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderGetter;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.HolderSet;
import net.minecraft.core.Registry;
import net.minecraft.core.SectionPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.server.level.WorldGenRegion;
import net.minecraft.world.RandomizableContainer;
import net.minecraft.world.level.BaseSpawner;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.SpawnData;
import net.minecraft.world.level.StructureManager;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.FeatureSorter;
import net.minecraft.world.level.block.Block;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.entity.BrushableBlockEntity;
import net.minecraft.world.level.block.entity.SpawnerBlockEntity;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.ChunkGenerator;
import net.minecraft.world.level.chunk.ChunkGeneratorStructureState;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.levelgen.GenerationStep;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.RandomSupport;
import net.minecraft.world.level.levelgen.WorldgenRandom;
import net.minecraft.world.level.levelgen.XoroshiroRandomSource;
import net.minecraft.world.level.levelgen.placement.FeaturePlacer;
import net.minecraft.world.level.levelgen.placement.PlacedFeature;
import net.minecraft.world.level.levelgen.structure.pools.StructurePoolElement;
import net.minecraft.world.level.levelgen.structure.pools.StructureTemplatePool;
import net.minecraft.world.level.levelgen.structure.BoundingBox;
import net.minecraft.world.level.levelgen.structure.Structure;
import net.minecraft.world.level.levelgen.structure.StructurePiece;
import net.minecraft.world.level.levelgen.structure.StructureSet;
import net.minecraft.world.level.levelgen.structure.StructureStart;
import net.minecraft.world.level.levelgen.synth.NormalNoise;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.ticks.ProtoChunkTicks;
import net.minecraft.world.ticks.SavedTick;

public class PlacementParity {
    record Run(String dimension, long seed, int radius) {}

    static final Run[] RUNS = {
        new Run("overworld", 0L, 160),
        new Run("overworld", 8L, 40),
        new Run("overworld", 1L, 160),
        new Run("overworld", -8935476845738935L, 120),
        new Run("overworld", 123456789L, 120),
        new Run("nether", 0L, 96),
        new Run("nether", 42L, 96),
        new Run("end", 0L, 96),
    };
    static final int STARTS_PER_STRUCTURE = 2;
    static final int CHUNKS_PER_PIECE = 4;
    static final Heightmap.Types[] HEIGHTMAPS = {
        Heightmap.Types.WORLD_SURFACE_WG, Heightmap.Types.WORLD_SURFACE, Heightmap.Types.OCEAN_FLOOR_WG,
        Heightmap.Types.OCEAN_FLOOR, Heightmap.Types.MOTION_BLOCKING, Heightmap.Types.MOTION_BLOCKING_NO_LEAVES
    };
    static Set<String> portedStructures = new HashSet<>();
    static Field featuresPerStep;
    static Field nextSpawnData;
    static Field brushableLoot;
    static long placementNanos;
    static int placedChunks;
    static Field brushableSeed;

    static long fnv(long hash, long value) {
        return (hash ^ (value & 0xFFFFFFFFL)) * 0x100000001b3L;
    }

    static Set<Long> targets(List<StructureStart> starts, Registry<Structure> structures) {
        Map<String, Integer> taken = new HashMap<>();
        Set<String> kinds = new HashSet<>();
        Set<Long> targets = new LinkedHashSet<>();
        for (StructureStart start : starts) {
            String name = structures.getKey(start.getStructure()).toString();
            if (!portedStructures.contains(name) || taken.merge(name, 1, Integer::sum) > STARTS_PER_STRUCTURE) {
                continue;
            }
            List<StructurePiece> pieces = start.getPieces();
            for (StructurePiece piece : List.of(pieces.get(0), pieces.get(pieces.size() - 1))) {
                BoundingBox box = piece.getBoundingBox();
                int added = 0;
                for (int x = box.minX() >> 4; x <= box.maxX() >> 4 && added < CHUNKS_PER_PIECE; x++) {
                    for (int z = box.minZ() >> 4; z <= box.maxZ() >> 4 && added < CHUNKS_PER_PIECE; z++) {
                        targets.add(ChunkPos.pack(x, z));
                        added++;
                    }
                }
            }
            for (StructurePiece piece : pieces) {
                if (kinds.add(BuiltInRegistries.STRUCTURE_PIECE.getKey(piece.getType()).toString())) {
                    BlockPos center = piece.getBoundingBox().getCenter();
                    targets.add(ChunkPos.pack(center.getX() >> 4, center.getZ() >> 4));
                }
            }
        }
        return targets;
    }

    @SuppressWarnings("unchecked")
    static void decorate(ChunkGenerator generator, WorldGenRegion region, ChunkAccess chunk) throws Exception {
        Registry<Structure> structureRegistry = StructureParity.registries.lookupOrThrow(Registries.STRUCTURE);
        Map<Integer, List<Structure>> structuresByStep = structureRegistry.stream().collect(Collectors.groupingBy(structure -> structure.step().ordinal()));
        List<FeatureSorter.StepFeatureData> featureList = ((Supplier<List<FeatureSorter.StepFeatureData>>) featuresPerStep.get(generator)).get();
        SectionPos sectionPos = SectionPos.of(chunk.getPos(), region.getMinSectionY());
        BlockPos origin = sectionPos.origin();
        WorldgenRandom random = new WorldgenRandom(new XoroshiroRandomSource(RandomSupport.generateUniqueSeed()));
        long decorationSeed = random.setDecorationSeed(region.getSeed(), origin.getX(), origin.getZ());
        Set<Holder<Biome>> possibleBiomes = new ObjectArraySet<>();
        ChunkPos.rangeClosed(sectionPos.chunk(), 1).forEach(chunkPos -> {
            for (LevelChunkSection section : region.getChunk(chunkPos.x(), chunkPos.z()).getSections()) {
                section.getBiomes().getAll(possibleBiomes::add);
            }
        });
        possibleBiomes.retainAll(generator.getBiomeSource().possibleBiomes());
        int featureStepCount = featureList.size();
        FeaturePlacer placer = new FeaturePlacer(region, generator);
        StructureManager structureManager = new StructureManager(region, null, null);
        int generationSteps = Math.max(GenerationStep.Decoration.values().length, featureStepCount);
        for (int stepIndex = 0; stepIndex < generationSteps; stepIndex++) {
            int index = 0;
            for (Structure structure : structuresByStep.getOrDefault(stepIndex, Collections.emptyList())) {
                random.setFeatureSeed(decorationSeed, index, stepIndex);
                if (portedStructures.contains(structureRegistry.getKey(structure).toString())) {
                    long begin = System.nanoTime();
                    for (StructureStart start : structureManager.startsForStructure(sectionPos.x(), sectionPos.z(), structure)) {
                        start.placeInChunk(region, structureManager, generator, random, PlacementRegion.writableArea(chunk), chunk.getPos());
                    }
                    placementNanos += System.nanoTime() - begin;
                }
                index++;
            }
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
            }
        }
    }

    static String position(BlockPos pos) {
        return pos.getX() + "," + pos.getY() + "," + pos.getZ();
    }

    static <T> void printTicks(String prefix, String kind, ProtoChunkTicks<T> ticks, Registry<T> registry) {
        for (SavedTick<T> tick : ticks.scheduledTicks()) {
            StructureParity.out.println(prefix + " tick " + kind + " " + registry.getKey(tick.type()) + " " + position(tick.pos()) + " " + tick.delay() + " " + tick.priority().getValue());
        }
    }

    static String describe(BlockEntity entity) throws Exception {
        if (entity == null) {
            return "pending";
        }
        StringBuilder line = new StringBuilder(BuiltInRegistries.BLOCK_ENTITY_TYPE.getKey(entity.getType()).toString());
        if (entity instanceof RandomizableContainer container && container.getLootTable() != null) {
            line.append(" loot=").append(container.getLootTable().identifier()).append(':').append(container.getLootTableSeed());
        }
        if (entity instanceof BrushableBlockEntity brushable && brushableLoot.get(brushable) != null) {
            ResourceKey<?> table = (ResourceKey<?>) brushableLoot.get(brushable);
            line.append(" loot=").append(table.identifier()).append(':').append(brushableSeed.getLong(brushable));
        }
        if (entity instanceof SpawnerBlockEntity spawner) {
            SpawnData data = (SpawnData) nextSpawnData.get(spawner.getSpawner());
            if (data != null) {
                line.append(" entity=").append(data.entityToSpawn().getStringOr("id", ""));
            }
        }
        return line.toString();
    }

    @SuppressWarnings("unchecked")
    static void print(String prefix, ProtoChunk chunk) throws Exception {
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
            StructureParity.out.println(prefix + " section " + sectionY + " blocks=" + hash);
            ShortList marks = post[index];
            long postHash = 0xcbf29ce484222325L;
            int count = 0;
            if (marks != null) {
                for (int i = 0; i < marks.size(); i++) {
                    postHash = fnv(postHash, marks.getShort(i));
                }
                count = marks.size();
            }
            StructureParity.out.println(prefix + " section " + sectionY + " post=" + count + ":" + postHash);
        }
        for (Heightmap.Types type : HEIGHTMAPS) {
            Heightmap heightmap = chunk.getOrCreateHeightmapUnprimed(type);
            StringBuilder line = new StringBuilder(prefix + " heightmap " + type.getSerializationKey() + "=");
            for (int z = 0; z < 16; z++) {
                for (int x = 0; x < 16; x++) {
                    line.append(heightmap.getFirstAvailable(x, z)).append(x == 15 && z == 15 ? "" : ",");
                }
            }
            StructureParity.out.println(line);
        }
        List<BlockPos> entities = new ArrayList<>(chunk.getBlockEntitiesPos());
        entities.sort(BlockPos::compareTo);
        for (BlockPos pos : entities) {
            StructureParity.out.println(prefix + " block_entity " + position(pos) + " " + describe(chunk.getBlockEntity(pos)));
        }
        for (net.minecraft.nbt.CompoundTag entity : chunk.getEntities()) {
            net.minecraft.nbt.ListTag pos = entity.getListOrEmpty("Pos");
            String line = prefix + " entity " + entity.getStringOr("id", "") + " " + pos.getDoubleOr(0, 0.0) + "," + pos.getDoubleOr(1, 0.0) + "," + pos.getDoubleOr(2, 0.0);
            if (entity.contains("LootTable")) {
                line += " loot=" + entity.getStringOr("LootTable", "") + ":" + entity.getLongOr("LootTableSeed", 0L);
            }
            if (entity.getBooleanOr("PersistenceRequired", false)) {
                line += " persistent";
            }
            for (net.minecraft.nbt.Tag rider : entity.getListOrEmpty("Passengers")) {
                line += " rider=" + ((net.minecraft.nbt.CompoundTag) rider).getStringOr("id", "");
            }
            StructureParity.out.println(line);
        }
        printTicks(prefix, "block", (ProtoChunkTicks<Block>) chunk.getBlockTicks(), BuiltInRegistries.BLOCK);
        printTicks(prefix, "fluid", (ProtoChunkTicks<Fluid>) chunk.getFluidTicks(), BuiltInRegistries.FLUID);
    }

    static void run(Run run, HolderLookup<StructureSet> structureSets, HolderGetter<NormalNoise> noises, boolean print) throws Exception {
        StructureParity.Dimension dimension = StructureParity.dimension(run.dimension());
        RandomState state = RandomState.createForTesting(noises, run.seed(), dimension.settings());
        ChunkGeneratorStructureState structureState = ChunkGeneratorStructureState.createForNormal(state, run.seed(), ChunkPos.ZERO, dimension.generator().getBiomeSource(), structureSets);
        place(run, dimension, state, structureState, print);
    }

    static void place(Run run, StructureParity.Dimension dimension, RandomState state, ChunkGeneratorStructureState structureState, boolean print) throws Exception {
        StructureParity.Run square = new StructureParity.Run(run.dimension(), run.seed(), run.radius(), 0);
        List<int[]> chunks = StructureParity.candidates(structureState, structureState.possibleStructureSets(), square, List.of(), null);
        Map<Long, ProtoChunk> generated = new HashMap<>();
        List<StructureStart> all = new ArrayList<>();
        for (int[] chunk : chunks) {
            all.addAll(StructureParity.generate(dimension, state, structureState, chunk, generated));
        }
        Registry<Structure> structures = StructureParity.registries.lookupOrThrow(Registries.STRUCTURE);
        for (long key : targets(all, structures)) {
            ChunkPos target = new ChunkPos(ChunkPos.getX(key), ChunkPos.getZ(key));
            Map<Long, ProtoChunk> view = new HashMap<>(generated);
            ProtoChunk[] region = PlacementRegion.terrain(run.seed(), state, dimension, target, view);
            WorldGenRegion worldGenRegion = PlacementRegion.region(run.seed(), dimension, state, region, view);
            decorate(dimension.generator(), worldGenRegion, region[4]);
            placedChunks++;
            for (int i = 0; i < 9 && print; i++) {
                print(run.dimension() + " " + run.seed() + " " + target.x() + "," + target.z() + " " + (i % 3 - 1) + "," + (i / 3 - 1), region[i]);
            }
            if (print) {
                printPlacedStarts(run.dimension() + " " + run.seed() + " " + target.x() + "," + target.z(), region[4], generated, structures);
            }
        }
    }

    static void printPlacedStarts(String prefix, ProtoChunk center, Map<Long, ProtoChunk> generated, Registry<Structure> structures) {
        List<Map.Entry<Structure, it.unimi.dsi.fastutil.longs.LongSet>> entries = new ArrayList<>(center.getAllReferences().entrySet());
        entries.sort(java.util.Comparator.comparing(entry -> structures.getKey(entry.getKey()).toString()));
        for (Map.Entry<Structure, it.unimi.dsi.fastutil.longs.LongSet> entry : entries) {
            for (long source : entry.getValue()) {
                ProtoChunk chunk = generated.get(source);
                StructureStart start = chunk == null ? null : chunk.getStartForStructure(entry.getKey());
                if (start != null) {
                    StructureParity.out.println(prefix + " placed " + start.createTag(StructureParity.serialization, ChunkPos.unpack(source)));
                }
            }
        }
    }

    public static void main(String[] args) throws Exception {
        try {
            run();
        } catch (Throwable error) {
            StringBuilder report = new StringBuilder();
            for (Throwable cause = error; cause != null; cause = cause.getCause()) {
                report.append("failure ").append(cause.getClass().getName()).append(": ").append(cause.getMessage()).append('\n');
                for (StackTraceElement element : cause.getStackTrace()) {
                    report.append("failure   at ").append(element).append('\n');
                }
            }
            java.nio.file.Files.writeString(java.nio.file.Path.of(System.getProperty("java.io.tmpdir"), "placement-parity-failure.txt"), report);
            throw error;
        }
    }

    static void run() throws Exception {
        StructureParity.setup();
        BuiltInRegistries.DATA_COMPONENT_INITIALIZERS.build(StructureParity.registries)
            .forEach(net.minecraft.core.component.DataComponentInitializers.PendingComponents::apply);
        PlacementRegion.setup();
        featuresPerStep = ChunkGenerator.class.getDeclaredField("featuresPerStep");
        featuresPerStep.setAccessible(true);
        nextSpawnData = BaseSpawner.class.getDeclaredField("nextSpawnData");
        nextSpawnData.setAccessible(true);
        brushableLoot = BrushableBlockEntity.class.getDeclaredField("lootTable");
        brushableSeed = BrushableBlockEntity.class.getDeclaredField("lootTableSeed");
        brushableLoot.setAccessible(true);
        brushableSeed.setAccessible(true);
        List<String> flatRuns = new ArrayList<>();
        try (BufferedReader input = new BufferedReader(new InputStreamReader(System.in))) {
            for (String line = input.readLine(); line != null; line = input.readLine()) {
                if (line.startsWith("structure ")) {
                    portedStructures.add(line.substring("structure ".length()));
                } else if (line.startsWith("flat ")) {
                    flatRuns.add(line.substring("flat ".length()));
                }
            }
        }
        HolderLookup<StructureSet> structureSets = StructureParity.registries.lookupOrThrow(Registries.STRUCTURE_SET);
        HolderGetter<NormalNoise> noises = StructureParity.registries.lookupOrThrow(Registries.NOISE);
        for (Run run : RUNS) {
            run(run, structureSets, noises, true);
        }
        for (String flat : flatRuns) {
            FlatParity.run(flat, structureSets, noises);
        }
        placementNanos = 0;
        placedChunks = 0;
        run(RUNS[0], structureSets, noises, false);
        StructureParity.out.printf("timing vanilla place_structures %d chunks %.1f ms%n", placedChunks, placementNanos / 1.0e6);
        StructureParity.out.flush();
    }
}
