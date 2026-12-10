import java.io.BufferedWriter;
import java.io.IOException;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.server.Bootstrap;
import net.minecraft.tags.TagKey;
import net.minecraft.world.level.BlockGetter;
import net.minecraft.world.level.EmptyBlockGetter;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.ScheduledTickAccess;
import net.minecraft.util.RandomSource;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.DoublePlantBlock;
import net.minecraft.world.level.block.SupportType;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.material.FlowingFluid;
import net.minecraft.world.level.material.FluidState;

public class BlockTraits {
    static final int SOLID = 1;
    static final int REPLACEABLE = 2;
    static final int SOURCE = 4;
    static final int LIQUID = 8;
    static final int OCCLUDES = 1 << 12;
    static final int CENTER = 1 << 18;
    static final int COLLISION_TOP = 1 << 24;
    static final int COLLISION_FULL = 1 << 25;
    static final int FLAMMABLE = 1 << 31;

    static String declaringClass(Class<?> type, String name, Class<?>... parameters) {
        for (Class<?> current = type; current != null; current = current.getSuperclass()) {
            try {
                current.getDeclaredMethod(name, parameters);
                return current.getSimpleName();
            } catch (NoSuchMethodException missing) {
            }
        }
        return "-";
    }

    static String shapeChain(Class<?> type) {
        List<String> chain = new ArrayList<>();
        for (Class<?> current = type; current != null && current != Block.class; current = current.getSuperclass()) {
            try {
                current.getDeclaredMethod("updateShape", BlockState.class, LevelReader.class, ScheduledTickAccess.class, BlockPos.class,
                    Direction.class, BlockPos.class, BlockState.class, RandomSource.class);
                chain.add(current.getSimpleName());
            } catch (NoSuchMethodException missing) {
            }
        }
        return chain.isEmpty() ? "-" : String.join(",", chain);
    }

    static String supportTag(Block block) throws IllegalAccessException {
        for (Class<?> current = block.getClass(); current != null; current = current.getSuperclass()) {
            for (Field field : current.getDeclaredFields()) {
                if (field.getType() == TagKey.class && !Modifier.isStatic(field.getModifiers())) {
                    field.setAccessible(true);
                    return ((TagKey<?>) field.get(block)).location().toString();
                }
            }
        }
        return "-";
    }

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        try (BufferedWriter out = Files.newBufferedWriter(Path.of(args[0]), StandardCharsets.UTF_8)) {
            java.lang.reflect.Field igniteField = net.minecraft.world.level.block.FireBlock.class.getDeclaredField("igniteOdds");
            java.lang.reflect.Field burnField = net.minecraft.world.level.block.FireBlock.class.getDeclaredField("burnOdds");
            igniteField.setAccessible(true);
            burnField.setAccessible(true);
            it.unimi.dsi.fastutil.objects.Object2IntMap<?> ignites = (it.unimi.dsi.fastutil.objects.Object2IntMap<?>) igniteField.get(net.minecraft.world.level.block.Blocks.FIRE);
            it.unimi.dsi.fastutil.objects.Object2IntMap<?> burns = (it.unimi.dsi.fastutil.objects.Object2IntMap<?>) burnField.get(net.minecraft.world.level.block.Blocks.FIRE);
            for (Block block : BuiltInRegistries.BLOCK) {
                out.write("fire " + ignites.getInt(block) + " " + burns.getInt(block) + " " + (block.defaultBlockState().ignitedByLava() ? 1 : 0) + "\n");
            }
            for (Block block : BuiltInRegistries.BLOCK) {
                String survive = declaringClass(block.getClass(), "canSurvive", BlockState.class, LevelReader.class, BlockPos.class);
                String placeOn = declaringClass(block.getClass(), "mayPlaceOn", BlockState.class, BlockGetter.class, BlockPos.class);
                String doublePlant = block instanceof DoublePlantBlock ? "1" : "0";
                out.write("block " + BuiltInRegistries.BLOCK.getKey(block) + " " + survive + " " + placeOn + " " + supportTag(block) + " " + doublePlant + " " + shapeChain(block.getClass()) + "\n");
            }
            java.lang.reflect.Method igniteOdds = net.minecraft.world.level.block.FireBlock.class.getDeclaredMethod("getIgniteOdds", BlockState.class);
            igniteOdds.setAccessible(true);
            for (int id = 0; id < Block.BLOCK_STATE_REGISTRY.size(); id++) {
                BlockState state = Block.BLOCK_STATE_REGISTRY.byId(id);
                FluidState fluid = state.getFluidState();
                int flags = (state.isSolid() ? SOLID : 0) | (state.canBeReplaced() ? REPLACEABLE : 0) | (state.liquid() ? LIQUID : 0);
                for (Direction direction : Direction.values()) {
                    if (Block.isShapeFullBlock(state.getFaceOcclusionShape(direction))) {
                        flags |= OCCLUDES << direction.ordinal();
                    }
                }
                for (Direction direction : Direction.values()) {
                    if (state.isFaceSturdy(EmptyBlockGetter.INSTANCE, BlockPos.ZERO, direction, SupportType.CENTER)) {
                        flags |= CENTER << direction.ordinal();
                    }
                }
                for (Direction direction : Direction.values()) {
                    if (Block.isFaceFull(state.getCollisionShape(EmptyBlockGetter.INSTANCE, BlockPos.ZERO), direction)) {
                        flags |= COLLISION_FULL << direction.ordinal();
                    }
                }
                if (!state.getCollisionShape(EmptyBlockGetter.INSTANCE, BlockPos.ZERO).getFaceShape(Direction.UP).isEmpty()) {
                    flags |= COLLISION_TOP;
                }
                if ((int) igniteOdds.invoke(net.minecraft.world.level.block.Blocks.FIRE, state) > 0) {
                    flags |= FLAMMABLE;
                }
                if (!fluid.isEmpty() && fluid.isSource()) {
                    flags |= SOURCE;
                }
                out.write("state " + Integer.toUnsignedString(flags) + " " + BuiltInRegistries.FLUID.getId(fluid.getType()) + " " + fluid.getAmount() + "\n");
            }
        }
    }
}
