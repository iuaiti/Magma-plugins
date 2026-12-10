import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import net.minecraft.core.BlockPos;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.tags.FluidTags;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.animal.pig.Pig;
import net.minecraft.world.entity.item.FallingBlockEntity;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.entity.BlockEntity;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.border.WorldBorder;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.phys.shapes.EntityCollisionContext;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;
import sun.misc.Unsafe;

final class PhysicsShells {
    static final int GRID = 96;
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

    static ShellLevel level() {
        ShellLevel level = allocate(ShellLevel.class);
        level.grid = new BlockState[GRID * GRID * GRID];
        java.util.Arrays.fill(level.grid, Blocks.AIR.defaultBlockState());
        level.far = new HashMap<>();
        level.entities = new HashMap<>();
        level.unloaded = new HashSet<>();
        level.border = new WorldBorder();
        return level;
    }

    static void place(Entity entity, ShellLevel level, AABB box) {
        Vec3 position = new Vec3((box.minX + box.maxX) / 2.0, box.minY, (box.minZ + box.maxZ) / 2.0);
        set(entity, Entity.class, "position", position);
        set(entity, Entity.class, "blockPosition", BlockPos.containing(position));
        set(entity, Entity.class, "bb", box);
        set(entity, Entity.class, "level", level);
    }

    static Vec3 collide(Entity entity, Vec3 movement) {
        try {
            Method method = Entity.class.getDeclaredMethod("collide", Vec3.class);
            method.setAccessible(true);
            return (Vec3) method.invoke(entity, movement);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    static final class ShellLevel extends ServerLevel {
        BlockState[] grid;
        Map<BlockPos, BlockState> far;
        Map<BlockPos, BlockEntity> entities;
        Set<Long> unloaded;
        WorldBorder border;

        ShellLevel() {
            super(null, null, null, null, null, null, null, false);
        }

        @Override
        public BlockState getBlockState(BlockPos pos) {
            if (this.isOutsideBuildHeight(pos)) {
                return Blocks.VOID_AIR.defaultBlockState();
            }
            int index = index(pos);
            return index < 0 ? this.far.getOrDefault(pos, Blocks.AIR.defaultBlockState()) : this.grid[index];
        }

        static int index(BlockPos pos) {
            int x = pos.getX() + HALF;
            int y = pos.getY() + HALF;
            int z = pos.getZ() + HALF;
            if (x < 0 || x >= GRID || y < 0 || y >= GRID || z < 0 || z >= GRID) {
                return -1;
            }
            return (y * GRID + z) * GRID + x;
        }

        void put(BlockPos pos, BlockState state) {
            int index = index(pos);
            if (index < 0) {
                this.far.put(pos.immutable(), state);
            } else {
                this.grid[index] = state;
            }
        }

        @Override
        public FluidState getFluidState(BlockPos pos) {
            return this.getBlockState(pos).getFluidState();
        }

        @Override
        public BlockEntity getBlockEntity(BlockPos pos) {
            return this.entities.get(pos);
        }

        @Override
        public BlockGetter getChunkForCollisions(int chunkX, int chunkZ) {
            return this.unloaded.contains(net.minecraft.world.level.ChunkPos.pack(chunkX, chunkZ)) ? null : this;
        }

        @Override
        public List<VoxelShape> getEntityCollisions(Entity source, AABB testArea) {
            return List.of();
        }

        @Override
        public int getMinY() {
            return -64;
        }

        @Override
        public int getHeight() {
            return 384;
        }

        @Override
        public WorldBorder getWorldBorder() {
            return this.border;
        }
    }

    static final class Body extends Pig {
        ShellLevel shell;
        boolean descending;
        boolean ground;
        boolean lava;
        float step;
        ItemStack held = ItemStack.EMPTY;
        ItemStack feet = ItemStack.EMPTY;

        Body() {
            super(null, null);
        }

        @Override
        public boolean isDescending() {
            return this.descending;
        }

        @Override
        public ItemStack getMainHandItem() {
            return this.held;
        }

        @Override
        public ItemStack getItemBySlot(EquipmentSlot slot) {
            return slot == EquipmentSlot.FEET ? this.feet : slot == EquipmentSlot.MAINHAND ? this.held : ItemStack.EMPTY;
        }

        @Override
        public boolean canStandOnFluid(FluidState fluid) {
            return this.lava && fluid.is(FluidTags.LAVA);
        }

        @Override
        public VoxelShape getLiquidCollisionShape() {
            return this.lava ? Block.column(16.0, 0.0, 8.0) : Shapes.empty();
        }

        @Override
        public float maxUpStep() {
            return this.step;
        }

        @Override
        public boolean onGround() {
            return this.ground;
        }

        @Override
        public Level level() {
            return this.shell;
        }
    }

    static final class Falling extends FallingBlockEntity {
        ShellLevel shell;

        Falling() {
            super(null, null);
        }

        @Override
        public boolean isDescending() {
            return false;
        }

        @Override
        public float maxUpStep() {
            return 0.0F;
        }

        @Override
        public boolean onGround() {
            return false;
        }

        @Override
        public Level level() {
            return this.shell;
        }
    }

    static final class Context extends EntityCollisionContext {
        Context(boolean descending, boolean placement, double bottom, ItemStack held, boolean fluids, Entity entity) {
            super(descending, placement, bottom, held, fluids, entity);
        }
    }

    static void type(Entity entity, EntityType<?> type) {
        set(entity, Entity.class, "type", type);
    }
}
