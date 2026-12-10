import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Predicate;
import net.minecraft.commands.arguments.blocks.BlockStateParser;
import it.unimi.dsi.fastutil.objects.Object2IntOpenHashMap;
import net.minecraft.core.BlockPos;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.util.RandomSource;
import net.minecraft.util.SpawnUtil;
import net.minecraft.world.entity.EntitySpawnReason;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.util.datafix.DataFixers;
import net.minecraft.world.entity.ai.village.poi.PoiManager;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.stats.ServerStatsCounter;
import net.minecraft.stats.Stat;
import net.minecraft.stats.Stats;
import net.minecraft.stats.StatsCounter;
import net.minecraft.world.DifficultyInstance;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.MobCategory;
import net.minecraft.world.entity.animal.fish.AbstractSchoolingFish;
import net.minecraft.world.entity.monster.cubemob.AbstractCubeMob;
import net.minecraft.world.entity.npc.CatSpawner;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.NaturalSpawner;
import net.minecraft.world.level.StructureManager;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.storage.ChunkIOErrorReporter;
import net.minecraft.world.level.chunk.storage.RegionStorageInfo;
import net.minecraft.world.level.levelgen.structure.BoundingBox;
import net.minecraft.world.level.levelgen.structure.BuiltinStructures;
import net.minecraft.world.level.levelgen.structure.Structure;
import net.minecraft.world.level.levelgen.structure.StructureStart;
import net.minecraft.world.level.levelgen.structure.pieces.PiecesContainer;
import net.minecraft.world.level.levelgen.structure.structures.SwampHutPiece;
import net.minecraft.world.level.levelgen.FlatLevelSource;
import net.minecraft.world.level.levelgen.LegacyRandomSource;
import net.minecraft.world.level.levelgen.PatrolSpawner;
import net.minecraft.world.level.levelgen.PhantomSpawner;
import net.minecraft.world.level.levelgen.WorldgenRandom;
import net.minecraft.world.level.storage.LevelData;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;

public class SpawnParity extends TickShell {
    static class ScriptedPlayer extends ServerPlayer {
        ScriptedPlayer() {
            super(null, null, null, null);
        }

        @Override
        public boolean isSpectator() {
            return false;
        }

        @Override
        public boolean isAlive() {
            return true;
        }
    }

    static class SpawnLevel extends ShellLevel {
        List<Player> watchers;
        List<Entity> mobs;
        boolean region;
        boolean quiet;
        BlockPos respawn;
        net.minecraft.world.level.border.WorldBorder border;
        PoiManager pois;
        long worldSeed;

        @Override
        public net.minecraft.world.level.border.WorldBorder getWorldBorder() {
            return this.border;
        }

        @Override
        public long getSeed() {
            return this.worldSeed;
        }

        @Override
        public Player getNearestPlayer(final double x, final double y, final double z, final double range, final Predicate<Entity> predicate) {
            double best = -1.0;
            Player result = null;
            for (Player player : this.watchers) {
                double distance = player.distanceToSqr(x, y, z);
                if ((range < 0.0 || distance < range * range) && (best == -1.0 || distance < best)) {
                    best = distance;
                    result = player;
                }
            }
            return result;
        }

        @Override
        public LevelData.RespawnData getRespawnData() {
            return LevelData.RespawnData.of(Level.OVERWORLD, this.respawn, 0.0F, 0.0F);
        }

        @Override
        public boolean canSpawnEntitiesInChunk(final ChunkPos pos) {
            return false;
        }

        @Override
        public List<Entity> getEntities(final Entity except, final AABB bb, final Predicate<? super Entity> selector) {
            List<Entity> found = new ArrayList<>();
            if (this.region) {
                return found;
            }
            for (Entity entity : this.mobs) {
                if (entity != except && entity.getBoundingBox().intersects(bb) && selector.test(entity)) {
                    found.add(entity);
                }
            }
            return found;
        }

        @Override
        public int getSkyDarken() {
            return this.region ? 0 : super.getSkyDarken();
        }

        @Override
        public boolean addFreshEntity(final Entity entity) {
            if (this.quiet) {
                return true;
            }
            this.mobs.add(entity);
            boolean baby = entity instanceof Mob mob && mob.isBaby();
            boolean resized = entity instanceof AbstractCubeMob cube && cube.getSize() != 1;
            String yaw = resized ? "masked" : entity.getType() == EntityTypes.CAMEL_HUSK ? "unturned" : String.valueOf(Float.floatToRawIntBits(entity.getYRot()));
            String size = entity instanceof AbstractCubeMob cube ? " size=" + cube.getSize() : "";
            out.println(label + " mob " + BuiltInRegistries.ENTITY_TYPE.getKey(entity.getType()) + " " + Double.doubleToRawLongBits(entity.getX()) + ","
                + Double.doubleToRawLongBits(entity.getY()) + "," + Double.doubleToRawLongBits(entity.getZ()) + " yaw=" + yaw
                + " baby=" + baby + size);
            return true;
        }

        @Override
        public PoiManager getPoiManager() {
            return this.pois;
        }

        @Override
        public DifficultyInstance getCurrentDifficultyAt(final BlockPos pos) {
            return new DifficultyInstance(this.getDifficulty(), this.gameTime, 0L, 0.0F);
        }
    }

    static final ChunkIOErrorReporter NO_POI_ERRORS = new ChunkIOErrorReporter() {
        @Override
        public void reportChunkLoadFailure(final Throwable throwable, final RegionStorageInfo info, final ChunkPos pos) {
            throw new IllegalStateException(throwable);
        }

        @Override
        public void reportChunkSaveFailure(final Throwable throwable, final RegionStorageInfo info, final ChunkPos pos) {
            throw new IllegalStateException(throwable);
        }
    };

    static PoiManager pois(SpawnLevel level) throws Exception {
        RegionStorageInfo info = new RegionStorageInfo("spawn-parity", Level.OVERWORLD, "poi");
        PoiManager manager = new PoiManager(info, Files.createTempDirectory("spawn-parity-poi"), DataFixers.getDataFixer(), false, (RegistryAccess) lookup, level);
        set(manager, net.minecraft.world.level.chunk.storage.SectionStorage.class, "errorReporter", NO_POI_ERRORS);
        return manager;
    }

    static void hut(SpawnLevel level, int west, int north, long seed) {
        Structure hut = lookup.lookupOrThrow(Registries.STRUCTURE).getOrThrow(BuiltinStructures.SWAMP_HUT).value();
        ChunkPos origin = new ChunkPos(west >> 4, north >> 4);
        StructureStart start = new StructureStart(hut, origin, 0, new PiecesContainer(List.of(new SwampHutPiece(RandomSource.create(seed), west, north))));
        chunk(level, origin.x(), origin.z()).setStartForStructure(hut, start);
        BoundingBox box = start.getBoundingBox();
        for (int x = box.minX() >> 4; x <= box.maxX() >> 4; x++) {
            for (int z = box.minZ() >> 4; z <= box.maxZ() >> 4; z++) {
                chunk(level, x, z).addReferenceForStructure(hut, origin.pack());
            }
        }
    }

    static BlockState state(String text) throws Exception {
        return BlockStateParser.parseForBlock(BuiltInRegistries.BLOCK, text, false).blockState();
    }

    static SpawnLevel spawnLevel(String dimension, String biome, int seaLevel) throws Exception {
        SpawnLevel level = level(SpawnLevel.class, dimension, biome, seaLevel);
        StructureManager structures = (StructureManager) unsafe.allocateInstance(StructureManager.class);
        set(structures, StructureManager.class, "level", level);
        set(level, ServerLevel.class, "structureManager", structures);
        set(level, Level.class, "dimension", Level.OVERWORLD);
        level.chunks.generator = (FlatLevelSource) unsafe.allocateInstance(FlatLevelSource.class);
        level.respawn = new BlockPos(1000, 0, 1000);
        level.watchers = new ArrayList<>();
        set(level, ServerLevel.class, "players", new ArrayList<ServerPlayer>());
        level.border = new net.minecraft.world.level.border.WorldBorder();
        level.mobs = new ArrayList<>();
        level.pois = pois(level);
        return level;
    }

    static void biomeAttributes(SpawnLevel level) throws Exception {
        net.minecraft.world.attribute.EnvironmentAttributeSystem.Builder builder = net.minecraft.world.attribute.EnvironmentAttributeSystem.builder();
        Method layers = net.minecraft.world.attribute.EnvironmentAttributeSystem.class.getDeclaredMethod(
            "addStaticLayers", net.minecraft.world.attribute.EnvironmentAttributeSystem.Builder.class, net.minecraft.world.level.LevelAccessor.class
        );
        layers.setAccessible(true);
        layers.invoke(null, builder, level);
        level.attributes = builder.build();
    }

    static MobCategory category(String name) {
        for (MobCategory category : MobCategory.values()) {
            if (category.getName().equals(name)) {
                return category;
            }
        }
        throw new IllegalArgumentException("unknown mob category " + name);
    }

    static void script(BufferedReader input) throws Exception {
        SpawnLevel level = null;
        String name = "";
        String line;
        while ((line = input.readLine()) != null) {
            int comment = line.indexOf('#');
            String text = (comment >= 0 ? line.substring(0, comment) : line).trim();
            if (text.isEmpty()) {
                continue;
            }
            String[] words = text.split("\\s+");
            int[] numbers = new int[words.length];
            for (int i = 1; i < words.length; i++) {
                try {
                    numbers[i] = Integer.parseInt(words[i]);
                } catch (NumberFormatException notNumber) {
                    numbers[i] = 0;
                }
            }
            switch (words[0]) {
                case "scenario" -> {
                    name = words[1];
                    label = name + " setup";
                    level = spawnLevel(words[2], words[3], numbers[4]);
                }
                case "fill" -> {
                    BlockState state = state(words[7]);
                    for (int y = numbers[2]; y <= numbers[5]; y++) {
                        for (int z = numbers[3]; z <= numbers[6]; z++) {
                            for (int x = numbers[1]; x <= numbers[4]; x++) {
                                rawSet(level, x, y, z, state);
                            }
                        }
                    }
                }
                case "set" -> rawSet(level, numbers[1], numbers[2], numbers[3], state(words[4]));
                case "start" -> {
                    start(level);
                    biomeAttributes(level);
                }
                case "seed" -> level.getRandom().setSeed(Long.parseLong(words[1]));
                case "worldseed" -> level.worldSeed = Long.parseLong(words[1]);
                case "difficulty" -> difficulty = net.minecraft.world.Difficulty.values()[numbers[1]];
                case "time" -> level.gameTime = Long.parseLong(words[1]);
                case "player" -> {
                    ServerPlayer player = (ServerPlayer) unsafe.allocateInstance(ScriptedPlayer.class);
                    Vec3 position = new Vec3(Double.parseDouble(words[1]), Double.parseDouble(words[2]), Double.parseDouble(words[3]));
                    set(player, Entity.class, "position", position);
                    set(player, Entity.class, "blockPosition", BlockPos.containing(position));
                    ServerStatsCounter stats = (ServerStatsCounter) unsafe.allocateInstance(ServerStatsCounter.class);
                    set(stats, StatsCounter.class, "stats", new Object2IntOpenHashMap<Stat<?>>());
                    set(player, ServerPlayer.class, "stats", stats);
                    level.watchers.add(player);
                    level.players().add(player);
                }
                case "rest" -> {
                    for (ServerPlayer player : level.players()) {
                        @SuppressWarnings("unchecked")
                        Object2IntOpenHashMap<Stat<?>> values = (Object2IntOpenHashMap<Stat<?>>) get(player.getStats(), StatsCounter.class, "stats");
                        values.put(Stats.CUSTOM.get(Stats.TIME_SINCE_REST), numbers[1]);
                    }
                }
                case "darken" -> set(level, Level.class, "skyDarken", numbers[1]);
                case "poi" -> level.pois.add(
                    new BlockPos(numbers[2], numbers[3], numbers[4]),
                    BuiltInRegistries.POINT_OF_INTEREST_TYPE.getOrThrow(ResourceKey.create(Registries.POINT_OF_INTEREST_TYPE, Identifier.parse(words[1])))
                );
                case "claim" -> {
                    BlockPos claimed = new BlockPos(numbers[1], numbers[2], numbers[3]);
                    level.pois.take(type -> true, (type, at) -> at.equals(claimed), claimed, 1);
                }
                case "hut" -> hut(level, numbers[1], numbers[2], Long.parseLong(words[3]));
                case "generate" -> {
                    label = name + " generate " + words[1] + "," + words[2] + " seed=" + words[3];
                    ChunkPos chunkPos = new ChunkPos(numbers[1], numbers[2]);
                    WorldgenRandom random = new WorldgenRandom(new LegacyRandomSource(0L));
                    random.setDecorationSeed(Long.parseLong(words[3]), chunkPos.getMinBlockX(), chunkPos.getMinBlockZ());
                    level.region = true;
                    NaturalSpawner.spawnMobsForChunkGeneration(level, chunkPos.getWorldPosition().atY(level.getMaxY()), chunkPos, random);
                    level.region = false;
                    out.println(label + " random=" + level.getRandom().nextLong());
                }
                case "custom" -> {
                    label = name + " custom";
                    int ids = entityIds;
                    level.quiet = true;
                    new PhantomSpawner().tick(level, true);
                    new PatrolSpawner().tick(level, true);
                    new CatSpawner().tick(level, true);
                    level.quiet = false;
                    out.println(label + " ids=" + (entityIds - ids) + " random=" + level.getRandom().nextLong());
                }
                case "respawn" -> level.respawn = new BlockPos(numbers[1], numbers[2], numbers[3]);
                case "position" -> {
                    label = name + " position " + words[2] + "," + words[3] + "," + words[4];
                    BlockPos start = new BlockPos(numbers[2], numbers[3], numbers[4]);
                    LevelChunk chunk = chunk(level, start.getX() >> 4, start.getZ() >> 4);
                    NaturalSpawner.spawnCategoryForPosition(category(words[1]), level, chunk, start, (type, at, pos, inChunk) -> true, (mob, inChunk) -> {});
                    out.println(label + " random=" + level.getRandom().nextLong());
                }
                case "chunk" -> {
                    label = name + " chunk " + words[2] + "," + words[3];
                    NaturalSpawner.spawnCategoryForChunk(category(words[1]), level, chunk(level, numbers[2], numbers[3]), (type, at, pos, inChunk) -> true, (mob, inChunk) -> {});
                    out.println(label + " random=" + level.getRandom().nextLong());
                }
                case "golem" -> {
                    label = name + " golem " + words[1] + "," + words[2] + "," + words[3];
                    BlockPos start = new BlockPos(numbers[1], numbers[2], numbers[3]);
                    SpawnUtil.trySpawnMob(EntityTypes.IRON_GOLEM, EntitySpawnReason.MOB_SUMMONED, level, start, 10, 8, 6, SpawnUtil.Strategy.LEGACY_IRON_GOLEM, false);
                    out.println(label + " random=" + level.getRandom().nextLong());
                }
                case "schools" -> {
                    for (int index = 0; index < level.mobs.size(); index++) {
                        if (level.mobs.get(index) instanceof AbstractSchoolingFish fish) {
                            out.println(name + " school " + index + " follower=" + fish.isFollower() + " followed=" + fish.hasFollowers());
                        }
                    }
                }
                case "end" -> out.println(name + " end mobs=" + level.mobs.size());
                default -> throw new IllegalArgumentException("unknown spawning script command " + words[0]);
            }
        }
    }

    public static void main(String[] args) throws Exception {
        setUp();
        try {
            script(new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8)));
        } catch (Throwable error) {
            for (Throwable cause = error; cause != null; cause = cause.getCause()) {
                out.println("failure " + cause);
                for (StackTraceElement element : cause.getStackTrace()) {
                    out.println("failure   at " + element);
                }
            }
            throw error;
        }
    }
}
