import java.io.BufferedOutputStream;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.stream.Collectors;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderGetter;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.LayeredRegistryAccess;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.RegistryDataLoader;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.RegistryLayer;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.tags.TagLoader;
import net.minecraft.util.datafix.DataFixers;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.StructureManager;
import net.minecraft.world.level.WorldGenLevel;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.BiomeSource;
import net.minecraft.world.level.biome.MultiNoiseBiomeSource;
import net.minecraft.world.level.biome.MultiNoiseBiomeSourceParameterList;
import net.minecraft.world.level.biome.MultiNoiseBiomeSourceParameterLists;
import net.minecraft.world.level.biome.TheEndBiomeSource;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.chunk.ChunkGeneratorStructureState;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.ChunkGenerator;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.chunk.Strategy;
import net.minecraft.world.level.chunk.UpgradeData;
import net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.structure.BoundingBox;
import net.minecraft.world.level.levelgen.structure.PoolElementStructurePiece;
import net.minecraft.world.level.levelgen.structure.Structure;
import net.minecraft.world.level.levelgen.structure.StructurePiece;
import net.minecraft.world.level.levelgen.structure.StructureSet;
import net.minecraft.world.level.levelgen.structure.StructureStart;
import net.minecraft.world.level.levelgen.structure.TemplateStructurePiece;
import net.minecraft.world.level.levelgen.structure.pieces.StructurePieceSerializationContext;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.world.level.levelgen.structure.placement.ConcentricRingsStructurePlacement;
import net.minecraft.world.level.levelgen.structure.pools.EmptyPoolElement;
import net.minecraft.world.level.levelgen.structure.pools.FeaturePoolElement;
import net.minecraft.world.level.levelgen.structure.pools.JigsawJunction;
import net.minecraft.world.level.levelgen.structure.pools.LegacySinglePoolElement;
import net.minecraft.world.level.levelgen.structure.pools.ListPoolElement;
import net.minecraft.world.level.levelgen.structure.pools.SinglePoolElement;
import net.minecraft.world.level.levelgen.structure.pools.StructurePoolElement;
import net.minecraft.world.level.levelgen.structure.templatesystem.StructurePlaceSettings;
import net.minecraft.world.level.levelgen.structure.templatesystem.StructureTemplateManager;
import net.minecraft.world.level.levelgen.synth.NormalNoise;
import net.minecraft.world.level.storage.LevelStorageSource;

public class StructureParity {
    record Run(String dimension, long seed, int radius, int rings) {}

    static final int REFERENCE_RADIUS = 64;

    static final Run[] RUNS = {
        new Run("overworld", 0L, 160, 128),
        new Run("overworld", 1L, 120, 19),
        new Run("overworld", -8935476845738935L, 120, 19),
        new Run("overworld", 123456789L, 120, 9),
        new Run("nether", 0L, 128, 0),
        new Run("nether", 42L, 96, 0),
        new Run("end", 0L, 160, 0),
        new Run("end", 1L, 120, 0),
    };

    static PrintStream out;
    static RegistryAccess.Frozen registries;
    static StructureTemplateManager templates;
    static PalettedContainerFactory containers;
    static StructurePieceSerializationContext serialization;
    static Field templateName;
    static Field templatePosition;
    static Field placeSettings;
    static Field feature;

    record Dimension(net.minecraft.world.level.chunk.ChunkGenerator generator, NoiseGeneratorSettings settings, int minY, int height, ResourceKey<Level> level) {
        NoiseBasedChunkGenerator noise() {
            return (NoiseBasedChunkGenerator) generator;
        }
    }

    static Dimension dimension(String name) {
        HolderGetter<NoiseGeneratorSettings> settings = registries.lookupOrThrow(Registries.NOISE_SETTINGS);
        Holder<NoiseGeneratorSettings> holder = settings.getOrThrow(ResourceKey.create(Registries.NOISE_SETTINGS, Identifier.withDefaultNamespace(name)));
        HolderGetter<MultiNoiseBiomeSourceParameterList> presets = registries.lookupOrThrow(Registries.MULTI_NOISE_BIOME_SOURCE_PARAMETER_LIST);
        BiomeSource source = switch (name) {
            case "nether" -> MultiNoiseBiomeSource.createFromPreset(presets.getOrThrow(MultiNoiseBiomeSourceParameterLists.NETHER));
            case "end" -> TheEndBiomeSource.create(registries.lookupOrThrow(Registries.BIOME));
            default -> MultiNoiseBiomeSource.createFromPreset(presets.getOrThrow(MultiNoiseBiomeSourceParameterLists.OVERWORLD));
        };
        ResourceKey<Level> level = switch (name) {
            case "nether" -> Level.NETHER;
            case "end" -> Level.END;
            default -> Level.OVERWORLD;
        };
        int minY = name.equals("overworld") ? -64 : 0;
        int height = name.equals("overworld") ? 384 : 256;
        return new Dimension(new NoiseBasedChunkGenerator(source, holder), holder.value(), minY, height, level);
    }

    static String box(BoundingBox bb) {
        return bb.minX() + "," + bb.minY() + "," + bb.minZ() + "," + bb.maxX() + "," + bb.maxY() + "," + bb.maxZ();
    }

    static String pos(BlockPos pos) {
        return pos.getX() + "," + pos.getY() + "," + pos.getZ();
    }

    @SuppressWarnings("unchecked")
    static String describe(StructurePoolElement element) throws Exception {
        if (element instanceof EmptyPoolElement) {
            return "empty";
        } else if (element instanceof LegacySinglePoolElement legacy) {
            return "legacy_single:" + legacy.getTemplateLocation();
        } else if (element instanceof SinglePoolElement single) {
            return "single:" + single.getTemplateLocation();
        } else if (element instanceof FeaturePoolElement featureElement) {
            return "feature:" + ((Holder<?>) feature.get(featureElement)).unwrapKey().orElseThrow().identifier();
        } else if (element instanceof ListPoolElement list) {
            List<String> inner = new ArrayList<>();
            for (StructurePoolElement each : list.getElements()) {
                inner.add(describe(each));
            }
            return "list[" + String.join(",", inner) + "]";
        }
        throw new IllegalStateException("unknown pool element " + element);
    }

    static String pieceLine(StructurePiece piece) throws Exception {
        StringBuilder line = new StringBuilder(BuiltInRegistries.STRUCTURE_PIECE.getKey(piece.getType()).toString());
        line.append(" bb=").append(box(piece.getBoundingBox()));
        line.append(" o=").append(piece.getOrientation() == null ? -1 : piece.getOrientation().get2DDataValue());
        line.append(" gd=").append(piece.getGenDepth());
        if (piece instanceof TemplateStructurePiece template) {
            StructurePlaceSettings settings = (StructurePlaceSettings) placeSettings.get(template);
            line.append(" template=").append(templateName.get(template));
            line.append(" pos=").append(pos((BlockPos) templatePosition.get(template)));
            line.append(" rot=").append(settings.getRotation().getSerializedName());
            line.append(" mirror=").append(settings.getMirror().getSerializedName());
            line.append(" pivot=").append(pos(settings.getRotationPivot()));
        } else if (piece instanceof PoolElementStructurePiece jigsaw) {
            line.append(" element=").append(describe(jigsaw.getElement()));
            line.append(" proj=").append(jigsaw.getElement().getProjection().getName());
            line.append(" pos=").append(pos(jigsaw.getPosition()));
            line.append(" rot=").append(jigsaw.getRotation().getSerializedName());
            line.append(" gld=").append(jigsaw.getGroundLevelDelta());
            line.append(" junctions=");
            List<String> junctions = new ArrayList<>();
            for (JigsawJunction junction : jigsaw.getJunctions()) {
                junctions.add(junction.getSourceX() + "," + junction.getSourceGroundY() + "," + junction.getSourceZ() + "," + junction.getDeltaY() + "," + junction.getDestProjection().getName());
            }
            line.append(String.join(";", junctions));
        }
        return line.toString();
    }

    static List<int[]> candidates(ChunkGeneratorStructureState state, List<Holder<StructureSet>> sets, Run run, List<ChunkPos> rings, List<String> lines) {
        List<int[]> chunks = new ArrayList<>();
        Set<Long> seen = new LinkedHashSet<>();
        List<int[]> order = new ArrayList<>();
        for (int x = -run.radius(); x < run.radius(); x++) {
            for (int z = -run.radius(); z < run.radius(); z++) {
                order.add(new int[] {x, z});
                seen.add(ChunkPos.pack(x, z));
            }
        }
        for (ChunkPos ring : rings) {
            if (seen.add(ChunkPos.pack(ring.x(), ring.z()))) {
                order.add(new int[] {ring.x(), ring.z()});
            }
        }
        for (int[] chunk : order) {
            List<String> names = new ArrayList<>();
            for (Holder<StructureSet> set : sets) {
                if (set.value().placement().isStructureChunk(state, chunk[0], chunk[1])) {
                    names.add(set.unwrapKey().orElseThrow().identifier().toString());
                }
            }
            if (!names.isEmpty()) {
                chunks.add(chunk);
                if (lines != null) {
                    lines.add(chunk[0] + "," + chunk[1] + " " + String.join(",", names));
                }
            }
        }
        return chunks;
    }

    static ProtoChunk emptyChunk(Dimension dimension, int x, int z) {
        return new ProtoChunk(new ChunkPos(x, z), UpgradeData.EMPTY, LevelHeightAccessor.create(dimension.minY(), dimension.height()), containers, null);
    }

    static WorldGenLevel level(Map<Long, ProtoChunk> chunks, ProtoChunk empty) {
        return (WorldGenLevel) Proxy.newProxyInstance(WorldGenLevel.class.getClassLoader(), new Class<?>[] {WorldGenLevel.class}, (proxy, method, args) -> {
            if (method.getName().equals("getChunk") && args.length >= 2 && args[0] instanceof Integer x && args[1] instanceof Integer z) {
                ProtoChunk chunk = chunks.get(ChunkPos.pack(x, z));
                return chunk == null ? empty : chunk;
            }
            throw new UnsupportedOperationException(method.getName());
        });
    }

    static void references(String prefix, Dimension dimension, Map<Long, ProtoChunk> chunks, int radius) {
        ProtoChunk empty = emptyChunk(dimension, 0, 0);
        WorldGenLevel level = level(chunks, empty);
        StructureManager manager = new StructureManager(null, null, null);
        Registry<Structure> structures = registries.lookupOrThrow(Registries.STRUCTURE);
        for (int x = -radius; x < radius; x++) {
            for (int z = -radius; z < radius; z++) {
                ProtoChunk target = emptyChunk(dimension, x, z);
                dimension.generator().createReferences(level, manager, target);
                List<Map.Entry<Structure, it.unimi.dsi.fastutil.longs.LongSet>> entries = new ArrayList<>(target.getAllReferences().entrySet());
                entries.sort(Comparator.comparing(entry -> structures.getKey(entry.getKey()).toString()));
                for (Map.Entry<Structure, it.unimi.dsi.fastutil.longs.LongSet> entry : entries) {
                    List<String> sources = new ArrayList<>();
                    for (long key : entry.getValue()) {
                        sources.add(ChunkPos.getX(key) + "," + ChunkPos.getZ(key));
                    }
                    out.println(prefix + " refs " + x + "," + z + " " + structures.getKey(entry.getKey()) + " " + String.join(";", sources));
                }
            }
        }
    }

    static List<StructureStart> generate(Dimension dimension, RandomState state, ChunkGeneratorStructureState structureState, int[] chunk) {
        return generate(dimension, state, structureState, chunk, new HashMap<>());
    }

    static List<StructureStart> generate(Dimension dimension, RandomState state, ChunkGeneratorStructureState structureState, int[] chunk, Map<Long, ProtoChunk> chunks) {
        ProtoChunk proto = emptyChunk(dimension, chunk[0], chunk[1]);
        chunks.put(ChunkPos.pack(chunk[0], chunk[1]), proto);
        StructureManager manager = new StructureManager(null, null, null);
        List<Holder<StructureSet>> sets = structureState.possibleStructureSets().stream()
            .filter(set -> set.value().placement().isStructureChunk(structureState, chunk[0], chunk[1]))
            .toList();
        try {
            Method create = ChunkGenerator.class.getDeclaredMethod("createStructuresForSets", List.class, HolderGetter.Provider.class,
                ChunkGeneratorStructureState.class, StructureManager.class, ChunkAccess.class, StructureTemplateManager.class, ResourceKey.class);
            create.setAccessible(true);
            create.invoke(dimension.generator(), sets, registries, structureState, manager, proto, templates, dimension.level());
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
        List<StructureStart> starts = new ArrayList<>();
        for (Holder<StructureSet> set : structureState.possibleStructureSets()) {
            for (StructureSet.StructureSelectionEntry entry : set.value().structures()) {
                StructureStart start = proto.getStartForStructure(entry.structure().value());
                if (start != null) {
                    starts.add(start);
                }
            }
        }
        return starts;
    }

    static void run(Run run, HolderLookup<StructureSet> structureSets, HolderGetter<NormalNoise> noises) throws Exception {
        Dimension dimension = dimension(run.dimension());
        String prefix = run.dimension() + " " + run.seed();
        RandomState state = RandomState.createForTesting(noises, run.seed(), dimension.settings());
        BiomeSource source = dimension.generator().getBiomeSource();
        ChunkGeneratorStructureState structureState = ChunkGeneratorStructureState.createForNormal(state, run.seed(), ChunkPos.ZERO, source, structureSets);
        List<Holder<StructureSet>> sets = structureState.possibleStructureSets();
        out.println(prefix + " sets " + sets.stream().map(set -> set.unwrapKey().orElseThrow().identifier().toString()).collect(Collectors.joining(",")));
        List<ChunkPos> rings = new ArrayList<>();
        for (Holder<StructureSet> set : sets) {
            if (set.value().placement() instanceof ConcentricRingsStructurePlacement placement) {
                List<ChunkPos> positions = structureState.getRingPositionsFor(placement);
                out.println(prefix + " rings " + set.unwrapKey().orElseThrow().identifier() + " " + positions.stream().map(p -> p.x() + "," + p.z()).collect(Collectors.joining(";")));
                rings.addAll(positions.subList(0, Math.min(run.rings(), positions.size())));
            }
        }
        List<String> candidateLines = new ArrayList<>();
        List<int[]> chunks = candidates(structureState, sets, run, rings, candidateLines);
        Map<Long, ProtoChunk> generated = new HashMap<>();
        List<StructureStart> all = new ArrayList<>();
        for (int index = 0; index < chunks.size(); index++) {
            int[] chunk = chunks.get(index);
            out.println(prefix + " candidate " + candidateLines.get(index));
            for (StructureStart start : generate(dimension, state, structureState, chunk, generated)) {
                all.add(start);
                Identifier id = registries.lookupOrThrow(Registries.STRUCTURE).getKey(start.getStructure());
                String startPrefix = prefix + " " + chunk[0] + "," + chunk[1] + " " + id;
                out.println(startPrefix + " start refs=" + start.getReferences() + " bb=" + box(start.getBoundingBox()) + " pieces=" + start.getPieces().size());
                List<StructurePiece> pieces = start.getPieces();
                for (int i = 0; i < pieces.size(); i++) {
                    out.println(startPrefix + " piece " + i + " " + pieceLine(pieces.get(i)));
                }
                ChunkPos chunkPos = new ChunkPos(chunk[0], chunk[1]);
                CompoundTag saved = start.createTag(serialization, chunkPos);
                out.println(startPrefix + " saved " + saved);
                StructureStart reloaded = StructureStart.load(serialization, saved, run.seed(), start.getStructure());
                out.println(startPrefix + " reloaded " + (reloaded == null ? "INVALID" : reloaded.createTag(serialization, chunkPos)));
            }
        }
        references(prefix, dimension, generated, Math.min(REFERENCE_RADIUS, run.radius() - 8));
        if (!run.dimension().equals("end")) {
            BeardParity.run(out, prefix, run.seed(), dimension, state, generated, all, containers);
        }
    }

    static void setup() throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        out = new PrintStream(new BufferedOutputStream(System.out, 1 << 16), false);
        templateName = TemplateStructurePiece.class.getDeclaredField("templateName");
        templatePosition = TemplateStructurePiece.class.getDeclaredField("templatePosition");
        placeSettings = TemplateStructurePiece.class.getDeclaredField("placeSettings");
        feature = FeaturePoolElement.class.getDeclaredField("feature");
        for (Field field : new Field[] {templateName, templatePosition, placeSettings, feature}) {
            field.setAccessible(true);
        }
        MultiPackResourceManager resources = new MultiPackResourceManager(PackType.SERVER_DATA, List.of(ServerPacksSource.createVanillaPackSource().fullResources()));
        LayeredRegistryAccess<RegistryLayer> layers = RegistryLayer.createRegistryAccess();
        List<Registry.PendingTags<?>> staticTags = TagLoader.loadTagsForExistingRegistries(resources, layers.getLayer(RegistryLayer.STATIC));
        List<HolderLookup.RegistryLookup<?>> lookups = TagLoader.buildUpdatedLookups(layers.getAccessForLoading(RegistryLayer.WORLD), staticTags);
        RegistryAccess.Frozen world = RegistryDataLoader.load(resources, lookups, RegistryDataLoader.WORLD_REGISTRIES, Runnable::run).join();
        staticTags.forEach(Registry.PendingTags::apply);
        registries = layers.replaceFrom(RegistryLayer.WORLD, world).compositeAccess();
        LevelStorageSource.LevelStorageAccess storage = LevelStorageSource.createDefault(Files.createTempDirectory("structure-parity")).createAccess("world");
        templates = new StructureTemplateManager(resources, storage, DataFixers.getDataFixer(), registries.lookupOrThrow(Registries.BLOCK));
        serialization = new StructurePieceSerializationContext(registries, templates);
        HolderLookup.RegistryLookup<Biome> biomes = registries.lookupOrThrow(Registries.BIOME);
        containers = PalettedContainerFactory.create(registries);
    }

    public static void main(String[] args) throws Exception {
        setup();
        HolderLookup<StructureSet> structureSets = registries.lookupOrThrow(Registries.STRUCTURE_SET);
        HolderGetter<NormalNoise> noises = registries.lookupOrThrow(Registries.NOISE);
        BeardParity.setup();
        BeardParity.printKernel(out);
        for (Run run : RUNS) {
            run(run, structureSets, noises);
        }
        out.flush();
    }
}
