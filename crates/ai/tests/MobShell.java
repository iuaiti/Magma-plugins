import java.lang.reflect.Field;
import java.util.ArrayList;
import java.util.EnumMap;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Predicate;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundSource;
import net.minecraft.util.Mth;
import net.minecraft.world.Difficulty;
import net.minecraft.world.level.block.CropBlock;
import net.minecraft.world.level.gameevent.GameEvent;
import net.minecraft.world.level.pathfinder.Node;
import net.minecraft.world.level.pathfinder.Path;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityFluidInteraction;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.ai.navigation.GroundPathNavigation;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.ai.sensing.Sensing;
import net.minecraft.world.Difficulty;
import net.minecraft.world.flag.FeatureFlags;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.DoorBlock;
import net.minecraft.world.level.block.SweetBerryBushBlock;
import net.minecraft.world.level.gamerules.GameRules;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.entity.ai.village.poi.PoiManager;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.entity.EntityTypeTest;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.level.pathfinder.PathType;
import net.minecraft.world.level.pathfinder.PathTypeCache;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import sun.misc.Unsafe;

final class MobShell {
    static final Unsafe UNSAFE = unsafe();
    static final int MIN_Y = -64;
    static final int HEIGHT = 384;
    static final int SEA_TOP = 6;

    interface Recorded {
        List<String> events();
    }

    static Unsafe unsafe() {
        try {
            Field field = Unsafe.class.getDeclaredField("theUnsafe");
            field.setAccessible(true);
            return (Unsafe) field.get(null);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    static <T> T allocate(Class<T> type) {
        try {
            T instance = type.cast(UNSAFE.allocateInstance(type));
            if (instance instanceof Entity) {
                set(instance, Entity.class, "fluidInteraction", new EntityFluidInteraction());
            }
            return instance;
        } catch (InstantiationException error) {
            throw new IllegalStateException(error);
        }
    }

    static void set(Object target, Class<?> owner, String name, Object value) {
        try {
            Field field = owner.getDeclaredField(name);
            field.setAccessible(true);
            field.set(target, value);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    static String bits(double value) {
        return Long.toString(Double.doubleToRawLongBits(value));
    }

    static int obstacle(int x, int z) {
        return Math.floorMod(x * 31 + z * 17, 7);
    }

    static boolean pond(int x, int z) {
        return Math.floorMod(x + z * 2, 5) < 2;
    }

    static boolean lily(int x, int z) {
        return Math.floorMod(x * 7 + z * 11, 3) == 0;
    }

    static boolean garden(int x, int z) {
        return Math.floorMod(x + z * 2, 3) == 0;
    }

    static int carrotAge(int x, int z) {
        return Math.min(7, Math.floorMod(x * 5 + z, 10));
    }

    static boolean grass(int x, int z) {
        return Math.floorMod(x * 5 + z * 3, 4) != 0;
    }

    static boolean lava(int x, int z) {
        return Math.floorMod(x * 3 + z * 7, 5) == 0;
    }

    static boolean torch(int x, int z) {
        return Math.floorMod(x * 13 + z * 29, 23) == 0;
    }

    static boolean snow(int x, int z) {
        return Math.floorMod(x + z, 2) == 0;
    }

    static boolean berry(int x, int z) {
        return Math.floorMod(x * 11 + z * 23, 61) == 7;
    }

    static boolean bamboo(int x, int z) {
        return Math.floorMod(x * 17 + z * 5, 331) == 3;
    }

    static Shell level(boolean onlyStone) {
        Shell level = allocate(Shell.class);
        level.onlyStone = onlyStone;
        level.players = new ArrayList<>();
        level.entities = new ArrayList<>();
        level.eaten = new HashSet<>();
        level.placed = new HashMap<>();
        level.rules = new GameRules(FeatureFlags.DEFAULT_FLAGS);
        level.paths = new PathTypeCache();
        set(level, ServerLevel.class, "pathTypesByPosCache", level.paths);
        return level;
    }

    static void place(Entity entity, double x, double y, double z, float width, float height) {
        Vec3 position = new Vec3(x, y, z);
        set(entity, Entity.class, "position", position);
        set(entity, Entity.class, "blockPosition", BlockPos.containing(x, y, z));
        set(entity, Entity.class, "bb", EntityDimensions.scalable(width, height).makeBoundingBox(position));
    }

    static void body(Mob mob, Shell level, int id) {
        set(mob, Entity.class, "level", level);
        set(mob, Entity.class, "id", id);
        set(mob, Entity.class, "dimensions", EntityDimensions.scalable(0.9F, 0.9F));
        set(mob, Entity.class, "eyeHeight", 0.765F);
        set(mob, Mob.class, "pathfindingMalus", new EnumMap<>(PathType.class));
        set(mob, Mob.class, "sensing", new Sensing(mob));
    }

    static Navigation navigation(Shell level, Mob mob, List<String> events) {
        Navigation navigation = allocate(Navigation.class);
        set(navigation, PathNavigation.class, "level", level);
        navigation.mover = mob;
        navigation.events = events;
        return navigation;
    }

    static HarnessPig mob(Shell level, long seed, int id) {
        HarnessPig mob = allocate(HarnessPig.class);
        body(mob, level, id);
        mob.random = RandomSource.create(seed);
        mob.alive = true;
        mob.events = new ArrayList<>();
        mob.navigation = navigation(level, mob, mob.events);
        mob.speedAttribute = 0.25;
        mob.step = 0.6F;
        mob.clearHome();
        mob.moveTo(0.5, 0.0, 0.5);
        mob.install();
        level.entities.add(mob);
        return mob;
    }

    static final class Shell extends ServerLevel {
        boolean onlyStone;
        boolean village;
        boolean grassy;
        long time;
        Difficulty difficulty = Difficulty.NORMAL;
        boolean lava;
        boolean flooded;
        boolean garden;
        boolean pond;
        boolean keepsBlocks;
        boolean standsOnStone;
        boolean den;
        boolean grove;
        boolean thunder;
        boolean reef;
        Map<Long, BlockState> placed;
        PathTypeCache paths;
        Set<Long> eaten;
        GameRules rules;
        List<ServerPlayer> players;
        List<Entity> entities;
        BlockPos door;
        boolean doorOpen;
        boolean dark;
        List<String> log;
        VillageShell.Pois pois;
        Map<Long, net.minecraft.world.level.block.entity.BellBlockEntity> bells;
        net.minecraft.world.level.border.WorldBorder border;

        Shell() {
            super(null, null, null, null, null, null, null, false);
        }

        @Override
        public net.minecraft.world.level.border.WorldBorder getWorldBorder() {
            if (this.border == null) {
                this.border = new net.minecraft.world.level.border.WorldBorder();
            }
            return this.border;
        }

        @Override
        public BlockState getBlockState(BlockPos pos) {
            if (pos.equals(this.door)) {
                return Blocks.OAK_DOOR.defaultBlockState().setValue(DoorBlock.OPEN, this.doorOpen);
            }
            if (pos.getY() < MIN_Y || pos.getY() >= MIN_Y + HEIGHT) {
                return Blocks.VOID_AIR.defaultBlockState();
            }
            BlockState placed = this.placed.get(pos.asLong());
            if (placed != null) {
                return placed;
            }
            if (this.grove && pos.getY() == 2 && bamboo(pos.getX(), pos.getZ())) {
                return Blocks.BAMBOO.defaultBlockState();
            }
            if (this.den && pos.getY() == 1 && torch(pos.getX(), pos.getZ())) {
                return Blocks.TORCH.defaultBlockState();
            }
            if (this.den && pos.getY() == 0 && obstacle(pos.getX(), pos.getZ()) != 0) {
                if (berry(pos.getX(), pos.getZ())) {
                    return Blocks.SWEET_BERRY_BUSH.defaultBlockState().setValue(SweetBerryBushBlock.AGE, 3);
                }
                if (snow(pos.getX(), pos.getZ())) {
                    return Blocks.SNOW.defaultBlockState();
                }
            }
            if (this.pond && pond(pos.getX(), pos.getZ()) && pos.getY() == -1) {
                return Blocks.WATER.defaultBlockState();
            }
            if (this.pond && pond(pos.getX(), pos.getZ()) && pos.getY() == 0) {
                return lily(pos.getX(), pos.getZ()) ? Blocks.LILY_PAD.defaultBlockState() : Blocks.AIR.defaultBlockState();
            }
            if (this.garden && garden(pos.getX(), pos.getZ()) && pos.getY() == -1) {
                return Blocks.FARMLAND.defaultBlockState();
            }
            if (this.garden && garden(pos.getX(), pos.getZ()) && pos.getY() == 0) {
                return Blocks.CARROTS.defaultBlockState().setValue(CropBlock.AGE, carrotAge(pos.getX(), pos.getZ()));
            }
            if (pos.getY() == -1 && this.grassy && grass(pos.getX(), pos.getZ())) {
                return this.eaten.contains(pos.asLong()) ? Blocks.DIRT.defaultBlockState() : Blocks.GRASS_BLOCK.defaultBlockState();
            }
            if (pos.getY() == -1 && this.lava && lava(pos.getX(), pos.getZ())) {
                return Blocks.LAVA.defaultBlockState();
            }
            if (pos.getY() <= -1) {
                return Blocks.STONE.defaultBlockState();
            }
            if (this.flooded) {
                if (pos.getY() >= SEA_TOP) {
                    return Blocks.AIR.defaultBlockState();
                }
                boolean rock = pos.getY() == 0 && obstacle(pos.getX(), pos.getZ()) == 0;
                return rock ? Blocks.STONE.defaultBlockState() : Blocks.WATER.defaultBlockState();
            }
            if (pos.getY() != 0) {
                return Blocks.AIR.defaultBlockState();
            }
            int kind = obstacle(pos.getX(), pos.getZ());
            if (this.onlyStone) {
                return kind == 0 ? Blocks.STONE.defaultBlockState() : Blocks.AIR.defaultBlockState();
            }
            return switch (kind) {
                case 0 -> Blocks.STONE.defaultBlockState();
                case 1 -> Blocks.SMOOTH_STONE_SLAB.defaultBlockState();
                case 2 -> Blocks.MOSS_CARPET.defaultBlockState();
                default -> Blocks.AIR.defaultBlockState();
            };
        }

        @Override
        public boolean setBlock(BlockPos pos, BlockState state, int flags, int limit) {
            if (pos.equals(this.door) && state.getBlock() instanceof DoorBlock) {
                this.doorOpen = state.getValue(DoorBlock.OPEN);
                this.record("setBlock " + pos.getX() + " " + pos.getY() + " " + pos.getZ() + " " + flags);
                return true;
            }
            this.eaten.add(pos.asLong());
            if (pos.equals(this.door)) {
                this.door = null;
            }
            if (this.garden || this.keepsBlocks) {
                this.placed.put(pos.asLong(), state);
                this.paths.invalidate(pos);
            }
            this.record("setBlock " + pos.getX() + " " + pos.getY() + " " + pos.getZ() + " " + flags);
            return true;
        }

        @Override
        public boolean destroyBlock(BlockPos pos, boolean drop, Entity breaker, int limit) {
            if (this.keepsBlocks) {
                this.placed.put(pos.asLong(), Blocks.AIR.defaultBlockState());
            }
            this.record("destroyBlock " + pos.getX() + " " + pos.getY() + " " + pos.getZ() + " " + drop + " " + (breaker == null ? -1 : breaker.getId()));
            return true;
        }

        @Override
        public net.minecraft.world.level.block.entity.BlockEntity getBlockEntity(BlockPos pos) {
            BlockState state = this.getBlockState(pos);
            if (this.bells == null || !state.is(Blocks.BELL)) {
                return null;
            }
            return this.bells.computeIfAbsent(pos.asLong(), key -> {
                net.minecraft.world.level.block.entity.BellBlockEntity bell = new net.minecraft.world.level.block.entity.BellBlockEntity(pos, state);
                bell.setLevel(this);
                return bell;
            });
        }

        @Override
        public void blockEvent(BlockPos pos, net.minecraft.world.level.block.Block block, int b0, int b1) {
            this.record("blockEvent " + pos.getX() + " " + pos.getY() + " " + pos.getZ() + " " + b0 + " " + b1);
        }

        @Override
        public net.minecraft.world.entity.raid.Raid getRaidAt(BlockPos pos) {
            return null;
        }

        @Override
        public int getNextEntityId() {
            return 1000;
        }

        @Override
        public boolean addFreshEntity(Entity entity) {
            Vec3 delta = entity.getDeltaMovement();
            this.record("spawn " + bits(delta.x) + " " + bits(delta.y) + " " + bits(delta.z));
            return true;
        }

        @Override
        public void levelEvent(Entity source, int type, BlockPos pos, int data) {
            this.record("levelEvent " + type + " " + pos.getX() + " " + pos.getY() + " " + pos.getZ());
        }

        @Override
        public void destroyBlockProgress(int id, BlockPos pos, int progress) {
            this.record("progress " + id + " " + pos.getX() + " " + pos.getY() + " " + pos.getZ() + " " + progress);
        }

        @Override
        public void broadcastEntityEvent(Entity entity, byte event) {
            ((Recorded) entity).events().add("event " + event);
        }

        @Override
        public void gameEvent(Holder<GameEvent> event, Vec3 position, GameEvent.Context context) {
        }

        @Override
        public void playSound(Entity except, double x, double y, double z, SoundEvent sound, SoundSource source, float volume, float pitch) {
            this.record("sound " + Integer.toString(Float.floatToRawIntBits(pitch)));
        }

        @Override
        public void playSound(Entity except, double x, double y, double z, Holder<SoundEvent> sound, SoundSource source, float volume, float pitch) {
            this.playSound(except, x, y, z, sound.value(), source, volume, pitch);
        }

        @Override
        public void playSound(Entity except, Entity source, SoundEvent sound, SoundSource category, float volume, float pitch) {
            this.record("sound " + sound.location().getPath() + " " + Float.floatToRawIntBits(volume) + " " + Float.floatToRawIntBits(pitch));
        }

        @Override
        public void playSound(Entity except, Entity source, Holder<SoundEvent> sound, SoundSource category, float volume, float pitch) {
            this.playSound(except, source, sound.value(), category, volume, pitch);
        }

        @Override
        public boolean noCollision(Entity entity, AABB box) {
            for (int x = Mth.floor(box.minX); x <= Mth.floor(box.maxX); x++) {
                for (int y = Mth.floor(box.minY); y <= Mth.floor(box.maxY); y++) {
                    for (int z = Mth.floor(box.minZ); z <= Mth.floor(box.maxZ); z++) {
                        if (this.getBlockState(new BlockPos(x, y, z)).is(Blocks.STONE) && box.intersects(x, y, z, x + 1, y + 1, z + 1)) {
                            return false;
                        }
                    }
                }
            }
            return true;
        }

        @Override
        public boolean loadedAndEntityCanStandOn(BlockPos pos, Entity entity) {
            return this.standsOnStone ? this.getBlockState(pos).is(Blocks.STONE) : super.loadedAndEntityCanStandOn(pos, entity);
        }

        @Override
        public GameRules getGameRules() {
            return this.rules;
        }

        @Override
        public long getGameTime() {
            return this.time;
        }

        @Override
        public Difficulty getDifficulty() {
            return this.difficulty;
        }

        @Override
        public boolean isBrightOutside() {
            return !this.dark;
        }

        @Override
        public boolean isThundering() {
            return this.thunder;
        }

        @Override
        public boolean canSeeSky(BlockPos pos) {
            return Math.floorMod(pos.getX() * 3 + pos.getZ() * 5 + pos.getY(), 4) != 0;
        }

        @Override
        public ChunkAccess getChunk(int chunkX, int chunkZ, ChunkStatus status, boolean loadOrGenerate) {
            if (!this.pond) {
                return null;
            }
            ShellChunk chunk = allocate(ShellChunk.class);
            chunk.level = this;
            chunk.x = chunkX;
            chunk.z = chunkZ;
            return chunk;
        }

        void record(String event) {
            if (this.log != null) {
                this.log.add(event);
                return;
            }
            ((Recorded) this.entities.get(0)).events().add(event);
        }

        @Override
        public FluidState getFluidState(BlockPos pos) {
            return this.getBlockState(pos).getFluidState();
        }

        @Override
        public int getMinY() {
            return MIN_Y;
        }

        @Override
        public int getSeaLevel() {
            return this.reef ? SEA_TOP : 63;
        }

        @Override
        public int getHeight() {
            return HEIGHT;
        }

        @Override
        public List<ServerPlayer> players() {
            return this.players;
        }

        @Override
        public boolean isVillage(BlockPos pos) {
            return this.pois == null ? this.village : super.isVillage(pos);
        }

        @Override
        public PoiManager getPoiManager() {
            return this.pois;
        }

        @Override
        public int getHeight(Heightmap.Types type, int x, int z) {
            return this.onlyStone && obstacle(x, z) == 0 ? 1 : 0;
        }

        @Override
        public List<Entity> getEntities(Entity except, AABB bb, Predicate<? super Entity> selector) {
            List<Entity> found = new ArrayList<>();
            for (Entity entity : this.entities) {
                if (entity != except && entity.getBoundingBox().intersects(bb) && selector.test(entity)) {
                    found.add(entity);
                }
            }
            return found;
        }

        @Override
        public <T extends Entity> List<T> getEntities(EntityTypeTest<Entity, T> type, AABB bb, Predicate<? super T> selector) {
            List<T> found = new ArrayList<>();
            for (Entity entity : this.entities) {
                T cast = type.tryCast(entity);
                if (cast != null && entity.getBoundingBox().intersects(bb) && selector.test(cast)) {
                    found.add(cast);
                }
            }
            return found;
        }
    }

    static final class ShellSection extends LevelChunkSection {
        Shell level;
        int x;
        int y;
        int z;

        ShellSection() {
            super((PalettedContainerFactory) null);
        }

        @Override
        public BlockState getBlockState(int sectionX, int sectionY, int sectionZ) {
            return this.level.getBlockState(new BlockPos(this.x * 16 + sectionX, this.y * 16 + sectionY, this.z * 16 + sectionZ));
        }

        @Override
        public boolean maybeHas(Predicate<BlockState> predicate) {
            return true;
        }
    }

    static final class ShellChunk extends LevelChunk {
        Shell level;
        int x;
        int z;

        ShellChunk() {
            super((net.minecraft.world.level.Level) null, (net.minecraft.world.level.ChunkPos) null);
        }

        @Override
        public LevelChunkSection getSection(int sectionIndex) {
            ShellSection section = allocate(ShellSection.class);
            section.level = this.level;
            section.x = this.x;
            section.y = sectionIndex;
            section.z = this.z;
            return section;
        }

        @Override
        public int getSectionIndexFromSectionY(int sectionY) {
            return sectionY;
        }
    }

    static class Navigation extends GroundPathNavigation {
        Mob mover;
        List<String> events;
        RandomSource script;
        boolean navigating;
        boolean floats;
        Vec3 target;
        Vec3 pathTarget;
        double speed;
        boolean reportsPath;
        boolean unreachable;
        boolean tongues;
        boolean sure;
        boolean chases;
        Path current;

        Navigation() {
            super(null, null);
        }

        @Override
        public boolean isDone() {
            return !this.navigating;
        }

        @Override
        public void stop() {
            this.navigating = false;
            this.events.add("stop");
        }

        @Override
        public void setCanFloat(boolean canFloat) {
            this.floats = canFloat;
        }

        boolean follow(Vec3 target, double speed) {
            boolean found = this.script.nextInt(5) != 0;
            this.navigating = found;
            this.target = target;
            this.speed = speed;
            return found;
        }

        @Override
        public boolean moveTo(double x, double y, double z, double speed) {
            boolean found = this.follow(new Vec3(x, y, z), speed);
            this.events.add("moveTo " + bits(x) + " " + bits(y) + " " + bits(z) + " " + bits(speed) + " " + found);
            return found;
        }

        @Override
        public boolean moveTo(Entity entity, double speed) {
            boolean found = this.follow(entity.position(), speed);
            this.events.add("moveToEntity " + entity.getId() + " " + bits(speed) + " " + found);
            return found;
        }

        @Override
        public boolean moveTo(Entity entity, int reach, double speed) {
            if (!this.chases) {
                return super.moveTo(entity, reach, speed);
            }
            boolean found = this.follow(entity.position(), speed);
            this.events.add("moveToEntity " + entity.getId() + " " + reach + " " + bits(speed) + " " + found);
            return found;
        }

        @Override
        public Path createPath(BlockPos target, int accuracy) {
            boolean found = this.sure || this.script.nextInt(5) != 0;
            this.events.add("createPath " + target.getX() + " " + target.getY() + " " + target.getZ() + " " + accuracy + " " + found);
            if (!found) {
                return null;
            }
            this.pathTarget = Vec3.atBottomCenterOf(target);
            return new Path(List.of(new Node(target.getX(), target.getY(), target.getZ())), target, !this.unreachable);
        }

        @Override
        public Path createPath(Entity target, int accuracy) {
            if (this.chases) {
                boolean found = this.script.nextInt(4) != 0;
                this.events.add("createPath " + target.getId() + " " + accuracy + " " + found);
                this.target = target.position();
                this.pathTarget = this.target;
                return found ? new Path(List.of(new Node(0, 0, 0)), target.blockPosition(), true) : null;
            }
            if (!this.tongues) {
                return super.createPath(target, accuracy);
            }
            boolean found = this.script.nextInt(5) != 0;
            int miss = this.script.nextInt(3);
            BlockPos block = target.blockPosition();
            this.events.add("createPathTo " + target.getId() + " " + accuracy + " " + found + " " + miss);
            if (!found) {
                return null;
            }
            return new Path(List.of(new Node(block.getX() + miss, block.getY(), block.getZ())), block, !this.unreachable);
        }

        @Override
        public Path createPath(BlockPos target, int accuracy, int length) {
            boolean found = this.script.nextInt(5) != 0;
            this.events.add("createPath " + target.getX() + " " + target.getY() + " " + target.getZ() + " " + accuracy + " " + length + " " + found);
            if (!found) {
                return null;
            }
            return new Path(List.of(new Node(target.getX(), target.getY(), target.getZ())), target, !this.unreachable);
        }

        @Override
        public boolean moveTo(Path path, double speed) {
            if (this.chases && path == null) {
                this.events.add("follow false " + bits(speed));
                this.navigating = false;
                this.speed = speed;
                return false;
            }
            this.events.add("follow true " + bits(speed));
            this.current = path;
            this.navigating = true;
            this.target = this.pathTarget;
            this.speed = speed;
            return true;
        }

        @Override
        public Path getPath() {
            if (!this.reportsPath) {
                return super.getPath();
            }
            return this.navigating ? this.current : null;
        }

        @Override
        public void setSpeedModifier(double speed) {
            this.events.add("speed " + bits(speed));
            this.speed = speed;
        }

        @Override
        public void tick() {
            if (!this.navigating) {
                return;
            }
            if (this.script.nextInt(10) == 0) {
                this.navigating = false;
            } else {
                this.mover.getMoveControl().setWantedPosition(this.target.x, this.target.y, this.target.z, this.speed);
            }
        }
    }
}
