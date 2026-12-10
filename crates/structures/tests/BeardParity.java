import it.unimi.dsi.fastutil.longs.LongSet;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import net.minecraft.core.Holder;
import net.minecraft.core.Registry;
import net.minecraft.core.registries.Registries;
import net.minecraft.server.level.WorldGenRegion;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.StructureManager;
import net.minecraft.world.level.WorldGenLevel;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.ChunkGenerator;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.chunk.UpgradeData;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.levelgen.Beardifier;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.NoiseSettings;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.blending.Blender;
import net.minecraft.world.level.levelgen.structure.BoundingBox;
import net.minecraft.world.level.levelgen.structure.Structure;
import net.minecraft.world.level.levelgen.structure.StructureStart;
import net.minecraft.world.level.levelgen.structure.TerrainAdjustment;

final class BeardParity {
    static final int STARTS_PER_FAMILY = 2;

    static Method doCreateNoiseBiomes;
    static Method buildTerrain;
    static Field kernel;
    static Field rigids;
    static Field junctions;

    static void setup() throws Exception {
        doCreateNoiseBiomes = ChunkGenerator.class.getDeclaredMethod(
            "doCreateNoiseBiomes", Blender.class, RandomState.class, ProtoChunk.class, PalettedContainerFactory.class
        );
        doCreateNoiseBiomes.setAccessible(true);
        buildTerrain = NoiseBasedChunkGenerator.class.getDeclaredMethod(
            "buildTerrain", ChunkAccess.class, Blender.class, RandomState.class, StructureManager.class, WorldGenRegion.class, Set.class, NoiseSettings.class
        );
        kernel = Beardifier.class.getDeclaredField("BEARD_KERNEL");
        rigids = Beardifier.class.getDeclaredField("pieces");
        junctions = Beardifier.class.getDeclaredField("junctions");
        buildTerrain.setAccessible(true);
        for (Field field : new Field[] {kernel, rigids, junctions}) {
            field.setAccessible(true);
        }
    }

    static long fnv(long hash, long value) {
        return (hash ^ (value & 0xFFFFFFFFL)) * 0x100000001b3L;
    }

    static void printKernel(PrintStream out) throws Exception {
        long hash = 0xcbf29ce484222325L;
        for (float value : (float[]) kernel.get(null)) {
            hash = fnv(hash, Float.floatToRawIntBits(value));
        }
        out.println("beard kernel " + hash);
    }

    static String family(String path) {
        if (path.startsWith("village_")) {
            return "village";
        }
        return path.startsWith("abandoned_camp_") ? "abandoned_camp" : path;
    }

    static Set<Long> targets(List<StructureStart> starts, Registry<Structure> structures) {
        Map<String, Integer> taken = new HashMap<>();
        Set<Long> targets = new LinkedHashSet<>();
        for (StructureStart start : starts) {
            if (start.getStructure().terrainAdaptation() == TerrainAdjustment.NONE) {
                continue;
            }
            String family = family(structures.getKey(start.getStructure()).getPath());
            if (taken.merge(family, 1, Integer::sum) > STARTS_PER_FAMILY) {
                continue;
            }
            BoundingBox box = start.getBoundingBox();
            targets.add(ChunkPos.pack(box.getCenter().getX() >> 4, box.getCenter().getZ() >> 4));
            targets.add(ChunkPos.pack(box.minX() >> 4, box.minZ() >> 4));
        }
        return targets;
    }

    static ProtoChunk target(ChunkPos pos, int minY, int height, PalettedContainerFactory containers, Registry<Structure> structures) {
        return new ProtoChunk(pos, UpgradeData.EMPTY, LevelHeightAccessor.create(minY, height), containers, null) {
            @Override
            public Map<Structure, LongSet> getAllReferences() {
                Map<Structure, LongSet> sorted = new TreeMap<>(Comparator.comparingInt(structures::getId));
                sorted.putAll(super.getAllReferences());
                return sorted;
            }

            @Override
            public void addEntity(final net.minecraft.world.entity.Entity entity) {
                if (entity.isPassenger()) {
                    return;
                }
                net.minecraft.nbt.CompoundTag tag = new net.minecraft.nbt.CompoundTag();
                tag.putString("id", net.minecraft.world.entity.EntityType.getKey(entity.getType()).toString());
                net.minecraft.nbt.ListTag position = new net.minecraft.nbt.ListTag();
                position.add(net.minecraft.nbt.DoubleTag.valueOf(entity.getX()));
                position.add(net.minecraft.nbt.DoubleTag.valueOf(entity.getY()));
                position.add(net.minecraft.nbt.DoubleTag.valueOf(entity.getZ()));
                tag.put("Pos", position);
                if (entity instanceof net.minecraft.world.entity.vehicle.ContainerEntity container && container.getContainerLootTable() != null) {
                    tag.putString("LootTable", container.getContainerLootTable().identifier().toString());
                    tag.putLong("LootTableSeed", container.getContainerLootTableSeed());
                }
                if (entity instanceof net.minecraft.world.entity.Mob mob && mob.isPersistenceRequired()) {
                    tag.putBoolean("PersistenceRequired", true);
                }
                if (entity.isVehicle()) {
                    net.minecraft.nbt.ListTag riders = new net.minecraft.nbt.ListTag();
                    for (net.minecraft.world.entity.Entity rider : entity.getPassengers()) {
                        net.minecraft.nbt.CompoundTag riderTag = new net.minecraft.nbt.CompoundTag();
                        riderTag.putString("id", net.minecraft.world.entity.EntityType.getKey(rider.getType()).toString());
                        riders.add(riderTag);
                    }
                    tag.put("Passengers", riders);
                }
                this.addEntity(tag);
            }
        };
    }

    @SuppressWarnings("unchecked")
    static void run(
        PrintStream out,
        String prefix,
        long seed,
        StructureParity.Dimension dimension,
        RandomState state,
        Map<Long, ProtoChunk> generated,
        List<StructureStart> starts,
        PalettedContainerFactory containers
    ) throws Exception {
        Registry<Structure> structures = StructureParity.registries.lookupOrThrow(Registries.STRUCTURE);
        NoiseGeneratorSettings settings = dimension.settings();
        for (long key : targets(starts, structures)) {
            ChunkPos pos = new ChunkPos(ChunkPos.getX(key), ChunkPos.getZ(key));
            String line = prefix + " beard " + pos.x() + "," + pos.z();
            ProtoChunk chunk = target(pos, dimension.minY(), dimension.height(), containers, structures);
            ProtoChunk source = generated.get(key);
            if (source != null) {
                chunk.setAllStarts(source.getAllStarts());
            }
            Map<Long, ProtoChunk> view = new HashMap<>(generated);
            view.put(key, chunk);
            WorldGenLevel level = StructureParity.level(view, StructureParity.emptyChunk(dimension, 0, 0));
            dimension.generator().createReferences(level, new StructureManager(null, null, null), chunk);
            Beardifier beardifier = Beardifier.forStructuresInChunk(new StructureManager(level, null, null), pos);
            out.println(line + " rigids=" + ((List<?>) rigids.get(beardifier)).size() + " junctions=" + ((List<?>) junctions.get(beardifier)).size());
            NoiseSettings noise = settings.noiseSettings().clampToHeightAccessor(chunk.getHeightAccessorForGeneration());
            long hash = 0xcbf29ce484222325L;
            for (int x = pos.getMinBlockX(); x <= pos.getMaxBlockX(); x++) {
                for (int z = pos.getMinBlockZ(); z <= pos.getMaxBlockZ(); z++) {
                    for (int y = noise.minY(); y < noise.minY() + noise.height(); y++) {
                        hash = fnv(hash, Float.floatToRawIntBits(beardifier.sampleValue(null, x, y, z)));
                    }
                }
            }
            out.println(line + " density=" + hash);
            ProtoChunk[] around = new ProtoChunk[9];
            for (int i = 0; i < 9; i++) {
                around[i] = i == 4 ? chunk : target(new ChunkPos(pos.x() + i % 3 - 1, pos.z() + i / 3 - 1), dimension.minY(), dimension.height(), containers, structures);
                doCreateNoiseBiomes.invoke(dimension.generator(), Blender.empty(), state, around[i], containers);
            }
            PlacementRegion.upscale(seed, around);
            if (noise.height() > 0) {
                Set<Holder<Biome>> possible = chunk.collectBiomesInPalette(new HashSet<>());
                buildTerrain.invoke(dimension.noise(), chunk, Blender.empty(), state, new StructureManager(level, null, null), null, possible, noise);
            }
            Heightmap.primeHeightmaps(chunk, ChunkStatus.FINAL_HEIGHTMAPS);
            Heightmap.copyHeightmap(chunk, Heightmap.Types.WORLD_SURFACE, Heightmap.Types.WORLD_SURFACE_WG);
            Heightmap.copyHeightmap(chunk, Heightmap.Types.OCEAN_FLOOR, Heightmap.Types.OCEAN_FLOOR_WG);
            print(out, line, chunk);
        }
    }

    static void print(PrintStream out, String prefix, ProtoChunk chunk) {
        for (int index = 0; index < chunk.getSectionsCount(); index++) {
            LevelChunkSection section = chunk.getSection(index);
            long hash = 0xcbf29ce484222325L;
            for (int y = 0; y < 16; y++) {
                for (int z = 0; z < 16; z++) {
                    for (int x = 0; x < 16; x++) {
                        hash = fnv(hash, Block.BLOCK_STATE_REGISTRY.getId(section.getBlockState(x, y, z)));
                    }
                }
            }
            out.println(prefix + " section " + chunk.getSectionYFromSectionIndex(index) + " blocks=" + hash);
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
    }
}
