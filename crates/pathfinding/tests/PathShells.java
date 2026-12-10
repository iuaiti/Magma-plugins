import java.lang.reflect.Field;
import java.util.EnumMap;
import java.util.HashMap;
import java.util.Map;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.server.level.ServerChunkCache;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.tags.FluidTags;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.animal.pig.Pig;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.border.WorldBorder;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.level.pathfinder.PathType;
import net.minecraft.world.level.pathfinder.PathTypeCache;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import sun.misc.Unsafe;

final class PathShells {
    static final int GRID = 128;
    static final int HALF = GRID / 2;
    static Unsafe unsafe;

    static {
        try {
            Field theUnsafe = Unsafe.class.getDeclaredField("theUnsafe");
            theUnsafe.setAccessible(true);
            unsafe = (Unsafe) theUnsafe.get(null);
        } catch (ReflectiveOperationException error) {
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

    static <T> T allocate(Class<T> type) {
        try {
            return type.cast(unsafe.allocateInstance(type));
        } catch (InstantiationException error) {
            throw new IllegalStateException(error);
        }
    }

    static ShellLevel level(int minY, int height, int seaLevel) {
        ShellLevel level = allocate(ShellLevel.class);
        level.grid = new BlockState[GRID * GRID * GRID];
        java.util.Arrays.fill(level.grid, Blocks.AIR.defaultBlockState());
        level.chunkMap = new HashMap<>();
        level.minY = minY;
        level.height = height;
        level.seaLevel = seaLevel;
        level.border = new WorldBorder();
        net.minecraft.server.dedicated.DedicatedServer server = allocate(net.minecraft.server.dedicated.DedicatedServer.class);
        set(server, net.minecraft.server.MinecraftServer.class, "debugSubscribers", new net.minecraft.util.debug.ServerDebugSubscribers(server));
        level.server = server;
        ShellChunkCache chunks = allocate(ShellChunkCache.class);
        chunks.level = level;
        level.chunks = chunks;
        set(level, ServerLevel.class, "pathTypesByPosCache", new PathTypeCache());
        return level;
    }

    static TestMob mob(ShellLevel level, EntityType<?> type, float width, float height, long seed) {
        TestMob mob = allocate(TestMob.class);
        mob.shell = level;
        mob.malus = new EnumMap<>(PathType.class);
        mob.random = RandomSource.create(seed);
        mob.step = 0.6F;
        mob.fall = 3;
        mob.followRange = 16.0;
        mob.speed = 0.25F;
        set(mob, Entity.class, "type", type);
        set(mob, Entity.class, "dimensions", EntityDimensions.scalable(width, height));
        mob.moveTo(0.0, 0.0, 0.0);
        mob.control = new MoveControl<>(mob);
        return mob;
    }

    static final class ShellLevel extends ServerLevel {
        BlockState[] grid;
        Map<Long, ShellChunk> chunkMap;
        int minY;
        int height;
        int seaLevel;
        long gameTime;
        WorldBorder border;
        ShellChunkCache chunks;
        net.minecraft.server.MinecraftServer server;

        ShellLevel() {
            super(null, null, null, null, null, null, null, false);
        }

        static int index(int x, int y, int z) {
            int gx = x + HALF;
            int gy = y + HALF;
            int gz = z + HALF;
            if (gx < 0 || gx >= GRID || gy < 0 || gy >= GRID || gz < 0 || gz >= GRID) {
                return -1;
            }
            int section = ((gy >> 4) * (GRID >> 4) + (gz >> 4)) * (GRID >> 4) + (gx >> 4);
            return section << 12 | ((gy & 15) << 8 | (gz & 15) << 4 | (gx & 15));
        }

        void put(int x, int y, int z, BlockState state) {
            int index = index(x, y, z);
            if (index < 0) {
                throw new IllegalArgumentException("a layout block is outside the grid");
            }
            this.grid[index] = state;
        }

        BlockState layout(BlockPos pos) {
            if (pos.getY() < this.minY || pos.getY() >= this.minY + this.height) {
                return Blocks.AIR.defaultBlockState();
            }
            int index = index(pos.getX(), pos.getY(), pos.getZ());
            return index < 0 ? Blocks.AIR.defaultBlockState() : this.grid[index];
        }

        @Override
        public BlockState getBlockState(BlockPos pos) {
            if (this.isOutsideBuildHeight(pos)) {
                return Blocks.VOID_AIR.defaultBlockState();
            }
            return this.layout(pos);
        }

        @Override
        public FluidState getFluidState(BlockPos pos) {
            return this.getBlockState(pos).getFluidState();
        }

        @Override
        public int getMinY() {
            return this.minY;
        }

        @Override
        public int getHeight() {
            return this.height;
        }

        @Override
        public int getSeaLevel() {
            return this.seaLevel;
        }

        @Override
        public long getGameTime() {
            return this.gameTime;
        }

        @Override
        public WorldBorder getWorldBorder() {
            return this.border;
        }

        @Override
        public ServerChunkCache getChunkSource() {
            return this.chunks;
        }

        @Override
        public net.minecraft.server.MinecraftServer getServer() {
            return this.server;
        }

        @Override
        public boolean canSeeSky(BlockPos pos) {
            for (int y = pos.getY(); y < HALF; y++) {
                if (!this.layout(new BlockPos(pos.getX(), y, pos.getZ())).isAir()) {
                    return false;
                }
            }
            return true;
        }
    }

    static final class ShellChunkCache extends ServerChunkCache {
        ShellLevel level;

        ShellChunkCache() {
            super(null, null, null, null, null, null, 0, 0, false, null);
        }

        @Override
        public LevelChunk getChunkNow(int x, int z) {
            return this.level.chunkMap.computeIfAbsent(net.minecraft.world.level.ChunkPos.pack(x, z), key -> {
                ShellChunk chunk = allocate(ShellChunk.class);
                chunk.shell = this.level;
                return chunk;
            });
        }
    }

    static final class ShellChunk extends LevelChunk {
        ShellLevel shell;

        ShellChunk() {
            super(null, null);
        }

        @Override
        public BlockState getBlockState(BlockPos pos) {
            return this.shell.layout(pos);
        }

        @Override
        public FluidState getFluidState(BlockPos pos) {
            return this.shell.layout(pos).getFluidState();
        }

        @Override
        public FluidState getFluidState(int x, int y, int z) {
            return this.shell.layout(new BlockPos(x, y, z)).getFluidState();
        }

        @Override
        public boolean isYSpaceEmpty(int yStartInclusive, int yEndInclusive) {
            return false;
        }

        @Override
        public BlockEntity getBlockEntity(BlockPos pos) {
            return null;
        }
    }
}
