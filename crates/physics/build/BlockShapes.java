import java.io.BufferedWriter;
import java.io.IOException;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import it.unimi.dsi.fastutil.doubles.DoubleList;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.LightBlock;
import net.minecraft.world.level.block.LiquidBlock;
import net.minecraft.world.level.block.PowderSnowBlock;
import net.minecraft.world.level.block.ScaffoldingBlock;
import net.minecraft.world.level.block.ShulkerBoxBlock;
import net.minecraft.world.entity.monster.Strider;
import net.minecraft.world.level.block.piston.MovingPistonBlock;
import net.minecraft.world.level.block.state.BlockBehaviour;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.FluidState;
import net.minecraft.world.level.material.Fluids;
import net.minecraft.world.phys.AABB;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.phys.shapes.CollisionContext;
import net.minecraft.world.phys.shapes.CubePointRange;
import net.minecraft.world.phys.shapes.CubeVoxelShape;
import net.minecraft.world.phys.shapes.DiscreteVoxelShape;
import net.minecraft.world.phys.shapes.Shapes;
import net.minecraft.world.phys.shapes.VoxelShape;

public class BlockShapes {
    static final int COLLISION_MOVES = 1;
    static final int OUTLINE_MOVES = 2;
    static final int VISUAL_FOLLOWS_COLLISION = 4;
    static final int VISUAL_MOVES = 8;
    static final int RULE_NONE = 0;
    static final int RULE_SCAFFOLDING = 1;
    static final int RULE_POWDER_SNOW = 2;
    static final int RULE_LIQUID = 3;
    static final int RULE_MOVING_PISTON = 4;
    static final int RULE_LIGHT = 5;
    static final int RULE_SHULKER_BOX = 6;
    static final BlockPos[] PROBES = {
        new BlockPos(1, 0, 0), new BlockPos(5, 3, -3), new BlockPos(17, 4, 9), new BlockPos(-40, 2, 33), new BlockPos(1000, -7, -999)
    };
    static final Direction.Axis[] AXES = {Direction.Axis.X, Direction.Axis.Y, Direction.Axis.Z};

    static Field shapeField;
    static Field offsetField;
    static Map<String, Integer> shapeIds = new HashMap<>();
    static List<String> shapes = new ArrayList<>();

    static DiscreteVoxelShape discrete(VoxelShape shape) throws ReflectiveOperationException {
        return (DiscreteVoxelShape) shapeField.get(shape);
    }

    static void bits(StringBuilder out, double value) {
        out.append(Double.doubleToRawLongBits(value));
    }

    static String describe(VoxelShape shape) throws ReflectiveOperationException {
        DiscreteVoxelShape grid = discrete(shape);
        StringBuilder out = new StringBuilder("{\"cube\":").append(shape instanceof CubeVoxelShape);
        out.append(",\"identity\":").append(shape == Shapes.empty() ? 1 : shape == Shapes.block() ? 2 : 0);
        out.append(",\"ranges\":[");
        StringBuilder coords = new StringBuilder("[");
        for (int axis = 0; axis < 3; axis++) {
            DoubleList list = shape.getCoords(AXES[axis]);
            out.append(axis > 0 ? "," : "").append(list instanceof CubePointRange);
            coords.append(axis > 0 ? ",[" : "[");
            for (int i = 0; i < list.size(); i++) {
                if (i > 0) {
                    coords.append(',');
                }
                bits(coords, list.getDouble(i));
            }
            coords.append(']');
        }
        out.append("],\"coords\":").append(coords).append("]");
        int sx = grid.getXSize(), sy = grid.getYSize(), sz = grid.getZSize();
        out.append(",\"sizes\":[").append(sx).append(',').append(sy).append(',').append(sz).append(']');
        out.append(",\"first\":[");
        for (int axis = 0; axis < 3; axis++) {
            out.append(axis > 0 ? "," : "").append(grid.firstFull(AXES[axis]));
        }
        out.append("],\"last\":[");
        for (int axis = 0; axis < 3; axis++) {
            out.append(axis > 0 ? "," : "").append(grid.lastFull(AXES[axis]));
        }
        out.append("],\"empty\":").append(shape.isEmpty()).append(",\"full\":[");
        boolean first = true;
        for (int x = 0; x < sx; x++) {
            for (int y = 0; y < sy; y++) {
                for (int z = 0; z < sz; z++) {
                    if (grid.isFull(x, y, z)) {
                        out.append(first ? "" : ",").append((x * sy + y) * sz + z);
                        first = false;
                    }
                }
            }
        }
        out.append("],\"boxes\":[");
        first = true;
        for (AABB box : shape.toAabbs()) {
            double[] corners = {box.minX, box.minY, box.minZ, box.maxX, box.maxY, box.maxZ};
            for (double corner : corners) {
                out.append(first ? "" : ",");
                bits(out, corner);
                first = false;
            }
        }
        return out.append("]}").toString();
    }

    static int id(VoxelShape shape) throws ReflectiveOperationException {
        String described = describe(shape);
        Integer known = shapeIds.get(described);
        if (known != null) {
            return known;
        }
        shapeIds.put(described, shapes.size());
        shapes.add(described);
        return shapes.size() - 1;
    }

    interface ShapeAt {
        VoxelShape at(BlockPos pos);
    }

    static int offsetFlag(BlockState state, VoxelShape base, ShapeAt shape, int flag) throws ReflectiveOperationException {
        if (base.isEmpty()) {
            return 0;
        }
        boolean moves = true;
        boolean stays = true;
        for (BlockPos probe : PROBES) {
            String actual = describe(shape.at(probe));
            moves &= actual.equals(describe(base.move(state.getOffset(probe))));
            stays &= actual.equals(describe(base));
        }
        if (moves) {
            return flag;
        }
        if (stays) {
            return 0;
        }
        throw new IllegalStateException(BuiltInRegistries.BLOCK.getKey(state.getBlock()) + " has a shape that neither moves with its offset nor stays");
    }

    static VoxelShape withoutOffset(BlockState state, ShapeAt shape) throws ReflectiveOperationException {
        Object function = offsetField.get(state);
        offsetField.set(state, null);
        try {
            return shape.at(BlockPos.ZERO);
        } finally {
            offsetField.set(state, function);
        }
    }

    static int offsetKind(BlockState state) {
        if (!state.hasOffsetFunction()) {
            return 0;
        }
        for (int x = -20; x < 20; x++) {
            for (int z = -20; z < 20; z++) {
                if (state.getOffset(new BlockPos(x, 0, z)).y != 0.0) {
                    return 2;
                }
            }
        }
        return 1;
    }

    static int detail(BlockState state) {
        Block block = state.getBlock();
        if (block instanceof ScaffoldingBlock) {
            return state.getValue(ScaffoldingBlock.DISTANCE) != 0 && state.getValue(ScaffoldingBlock.BOTTOM) ? 1 : 0;
        }
        if (block instanceof LiquidBlock) {
            return state.getValue(LiquidBlock.LEVEL) == 0 ? 1 : 0;
        }
        if (block instanceof ShulkerBoxBlock) {
            return state.getValue(ShulkerBoxBlock.FACING).ordinal();
        }
        return 0;
    }

    static int fluid(FluidState fluid) {
        int family = fluid.isEmpty() ? 0 : fluid.getType() == Fluids.WATER ? 1 : fluid.getType() == Fluids.LAVA ? 2 : 3;
        return BuiltInRegistries.FLUID.getId(fluid.getType()) | fluid.getAmount() << 8 | (fluid.isSource() ? 1 << 12 : 0) | family << 13;
    }

    static int rule(Block block) {
        if (block instanceof ScaffoldingBlock) {
            return RULE_SCAFFOLDING;
        }
        if (block instanceof PowderSnowBlock) {
            return RULE_POWDER_SNOW;
        }
        if (block instanceof LiquidBlock) {
            return RULE_LIQUID;
        }
        if (block instanceof MovingPistonBlock) {
            return RULE_MOVING_PISTON;
        }
        if (block instanceof LightBlock) {
            return RULE_LIGHT;
        }
        if (block instanceof ShulkerBoxBlock) {
            return RULE_SHULKER_BOX;
        }
        return RULE_NONE;
    }

    static VoxelShape named(Class<?> owner, String name) throws ReflectiveOperationException {
        Field field = owner.getDeclaredField(name);
        field.setAccessible(true);
        return (VoxelShape) field.get(null);
    }

    static Strider strider() throws ReflectiveOperationException {
        Field theUnsafe = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
        theUnsafe.setAccessible(true);
        return (Strider) ((sun.misc.Unsafe) theUnsafe.get(null)).allocateInstance(Strider.class);
    }

    static float floatCall(Block block, String name) throws ReflectiveOperationException {
        Method method = BlockBehaviour.class.getDeclaredMethod(name);
        method.setAccessible(true);
        return (float) method.invoke(block);
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        shapeField = VoxelShape.class.getDeclaredField("shape");
        shapeField.setAccessible(true);
        offsetField = BlockBehaviour.BlockStateBase.class.getDeclaredField("offsetFunction");
        offsetField.setAccessible(true);
        if (id(Shapes.empty()) != 0 || id(Shapes.block()) != 1) {
            throw new IllegalStateException("the empty shape and the block take the first two ids");
        }
        CollisionContext empty = CollisionContext.empty();
        EmptyBlockGetter level = EmptyBlockGetter.INSTANCE;
        StringBuilder states = new StringBuilder();
        for (int stateId = 0; stateId < Block.BLOCK_STATE_REGISTRY.size(); stateId++) {
            BlockState state = Block.BLOCK_STATE_REGISTRY.byId(stateId);
            Block block = state.getBlock();
            ShapeAt collisionAt = pos -> state.getCollisionShape(level, pos, empty);
            ShapeAt outlineAt = pos -> state.getShape(level, pos, empty);
            ShapeAt visualAt = pos -> state.getVisualShape(level, pos, empty);
            VoxelShape collision = withoutOffset(state, collisionAt);
            VoxelShape outline = withoutOffset(state, outlineAt);
            VoxelShape visual = withoutOffset(state, visualAt);
            VoxelShape interaction = state.getInteractionShape(level, BlockPos.ZERO);
            int flags = 0;
            if (state.hasOffsetFunction()) {
                flags |= offsetFlag(state, collision, collisionAt, COLLISION_MOVES);
                flags |= offsetFlag(state, outline, outlineAt, OUTLINE_MOVES);
                flags |= offsetFlag(state, visual, visualAt, VISUAL_MOVES);
            }
            Class<?> declaring = null;
            for (Class<?> type = block.getClass(); type != null && declaring == null; type = type.getSuperclass()) {
                for (Method method : type.getDeclaredMethods()) {
                    if (method.getName().equals("getVisualShape") && method.getParameterCount() == 4) {
                        declaring = type;
                    }
                }
            }
            if (declaring == BlockBehaviour.class) {
                flags |= VISUAL_FOLLOWS_COLLISION;
            }
            if (stateId > 0) {
                states.append(',');
            }
            states.append('[').append(id(collision)).append(',').append(id(outline)).append(',').append(id(interaction))
                .append(',').append(id(visual)).append(',').append(flags).append(',').append(detail(state)).append(',').append(fluid(state.getFluidState())).append(']');
        }
        StringBuilder blocks = new StringBuilder();
        for (int blockId = 0; blockId < BuiltInRegistries.BLOCK.size(); blockId++) {
            Block block = BuiltInRegistries.BLOCK.byId(blockId);
            BlockState state = block.defaultBlockState();
            if (blockId > 0) {
                blocks.append(',');
            }
            blocks.append('[').append(offsetKind(state))
                .append(',').append(Float.floatToRawIntBits(floatCall(block, "getMaxHorizontalOffset")))
                .append(',').append(Float.floatToRawIntBits(floatCall(block, "getMaxVerticalOffset")))
                .append(',').append(rule(block))
                .append(',').append(BuiltInRegistries.ITEM.getId(block.asItem()))
                .append(']');
        }
        String namedShapes = "{\"scaffolding_stable\":" + id(named(ScaffoldingBlock.class, "SHAPE_STABLE"))
            + ",\"scaffolding_unstable_bottom\":" + id(named(ScaffoldingBlock.class, "SHAPE_UNSTABLE_BOTTOM"))
            + ",\"scaffolding_below_block\":" + id(named(ScaffoldingBlock.class, "SHAPE_BELOW_BLOCK"))
            + ",\"powder_snow_falling\":" + id(named(PowderSnowBlock.class, "FALLING_COLLISION_SHAPE"))
            + ",\"strider_liquid\":" + id(strider().getLiquidCollisionShape()) + "}";
        try (BufferedWriter out = Files.newBufferedWriter(Path.of(args[0]), StandardCharsets.UTF_8)) {
            out.write("{\"shapes\":[");
            out.write(String.join(",", shapes));
            out.write("],\"states\":[");
            out.write(states.toString());
            out.write("],\"blocks\":[");
            out.write(blocks.toString());
            out.write("],\"named\":");
            out.write(namedShapes);
            out.write("}");
        }
    }
}
