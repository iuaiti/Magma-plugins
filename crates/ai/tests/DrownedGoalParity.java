import java.io.PrintStream;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.server.Bootstrap;
import net.minecraft.util.Mth;
import net.minecraft.util.RandomSource;
import net.minecraft.world.Difficulty;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.ai.control.BodyRotationControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.goal.WrappedGoal;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.phys.Vec3;

public class DrownedGoalParity {
    static final String[] GOALS = {"turtleEgg", "lookAtPlayer", "lookAround", "goToWater", "trident", "attack", "beach", "swimUp", "stroll"};
    static final String[] TARGETS = {"hurtBy", "player", "villager", "golem", "axolotl", "turtle"};
    static final double SURFACE = 6.0;
    static final double CEILING = 7.0;
    static final double DRAG = 0.9;
    static final int ROCK_Y = 5;

    static String bits(float value) {
        return Integer.toString(Float.floatToRawIntBits(value));
    }

    static float angle(RandomSource script) {
        return (script.nextFloat() - 0.5F) * 720.0F;
    }

    static double offset(RandomSource script, double spread) {
        return (script.nextDouble() - 0.5) * spread;
    }

    static ItemStack stack(Item item) {
        ItemStack stack = MobShell.allocate(ItemStack.class);
        MobShell.set(stack, ItemStack.class, "item", item.builtInRegistryHolder());
        MobShell.set(stack, ItemStack.class, "count", 1);
        return stack;
    }

    public static void main(String[] args) {
        PrintStream out = System.out;
        PrintStream err = System.err;
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        int ticks = Integer.parseInt(args[0]);
        try {
            for (int index = 1; index < args.length; index++) {
                run(out, Long.parseLong(args[index]), ticks);
            }
        } catch (Throwable error) {
            err.println("failure " + error);
            for (StackTraceElement frame : error.getStackTrace()) {
                err.println("  " + frame);
            }
            Throwable cause = error.getCause();
            if (cause != null) {
                err.println("cause " + cause);
                for (StackTraceElement frame : cause.getStackTrace()) {
                    err.println("  " + frame);
                }
            }
            throw error;
        }
    }

    static void change(
        RandomSource script, MobShell.Shell level, HarnessDrowned mob, Watcher[] players, HarnessDrowned kin, List<BlockPos> rocks, double[] position
    ) {
        switch (script.nextInt(24)) {
            case 0, 1 -> {
                Watcher watcher = players[script.nextInt(2)];
                double x = watcher.getX() + offset(script, 4.0);
                double z = watcher.getZ() + offset(script, 4.0);
                watcher.moveTo(x, script.nextDouble() * SURFACE, z);
            }
            case 2 -> players[script.nextInt(2)].spectator = script.nextInt(6) == 0;
            case 3 -> players[script.nextInt(2)].visibility = script.nextBoolean() ? 1.0 : 0.3;
            case 4 -> players[script.nextInt(2)].alive = script.nextInt(6) != 0;
            case 5 -> {
                int index = script.nextInt(3);
                mob.hurtBy = index < 2 ? players[index] : kin;
                mob.hurtByTime = mob.tickCount;
            }
            case 6 -> {
                Watcher watcher = players[script.nextInt(2)];
                watcher.creative = script.nextInt(5) == 0;
                watcher.getAbilities().invulnerable = watcher.creative;
            }
            case 7 -> level.difficulty = script.nextInt(8) == 0 ? Difficulty.PEACEFUL : Difficulty.NORMAL;
            case 8 -> level.dark = script.nextBoolean();
            case 9 -> mob.mainHand = script.nextInt(4) != 0 ? stack(Items.TRIDENT) : ItemStack.EMPTY;
            case 10 -> {
                Watcher watcher = players[script.nextInt(2)];
                watcher.inWater = script.nextBoolean();
            }
            case 11 -> position[1] = script.nextDouble() * CEILING;
            case 12 -> {
                int x = Mth.floor(position[0]) + script.nextInt(7) - 3;
                int z = Mth.floor(position[2]) + script.nextInt(7) - 3;
                BlockPos rock = new BlockPos(x, ROCK_Y, z);
                level.placed.put(rock.asLong(), Blocks.STONE.defaultBlockState());
                level.paths.invalidate(rock);
                rocks.add(rock);
            }
            case 13 -> {
                for (BlockPos rock : rocks) {
                    level.placed.remove(rock.asLong());
                    level.paths.invalidate(rock);
                }
                rocks.clear();
            }
            case 14 -> mob.rouse();
            default -> {
            }
        }
    }

    static List<String> running(GoalSelector selector, String[] labels) {
        List<String> running = new ArrayList<>();
        int index = 0;
        for (WrappedGoal goal : selector.getAvailableGoals()) {
            if (goal.isRunning()) {
                running.add(labels[index]);
            }
            index++;
        }
        return running;
    }

    static void run(PrintStream out, long seed, int ticks) {
        RandomSource script = RandomSource.create(seed);
        MobShell.Shell level = MobShell.level(true);
        level.flooded = true;
        level.reef = true;
        HarnessDrowned mob = HarnessDrowned.create(level, seed + 1, 7);
        mob.ground = true;
        mob.setYRot(angle(script));
        mob.yHeadRot = angle(script);
        mob.yBodyRot = angle(script);
        if (script.nextBoolean()) {
            mob.mainHand = stack(Items.TRIDENT);
        }
        Watcher[] players = new Watcher[2];
        for (int index = 0; index < players.length; index++) {
            Watcher watcher = Watcher.create(level, 20 + index);
            watcher.moveTo(offset(script, 24.0), 0.0, offset(script, 24.0));
            players[index] = watcher;
        }
        HarnessDrowned kin = HarnessDrowned.create(level, seed + 2, 30);
        kin.moveTo(offset(script, 16.0), 0.0, offset(script, 16.0));
        mob.install(level, script);
        mob.events.clear();
        BodyRotationControl body = new BodyRotationControl(mob);
        List<BlockPos> rocks = new ArrayList<>();
        double[] position = {0.5, 0.0, 0.5};
        for (int tick = 0; tick < ticks; tick++) {
            change(script, level, mob, players, kin, rocks, position);
            level.time++;
            mob.tickCount++;
            mob.moveTo(position[0], position[1], position[2]);
            mob.xo = position[0];
            mob.yo = position[1];
            mob.zo = position[2];
            mob.wet = position[1] < SURFACE;
            mob.think();
            Vec3 delta = mob.getDeltaMovement();
            double x = position[0] + delta.x;
            double y = position[1] + delta.y;
            double z = position[2] + delta.z;
            if (mob.zza != 0.0F) {
                if (mob.navigation.navigating) {
                    x += (mob.navigation.target.x - x) * 0.25;
                    y += (mob.navigation.target.y - y) * 0.25;
                    z += (mob.navigation.target.z - z) * 0.25;
                }
                x += offset(script, 0.3);
                z += offset(script, 0.3);
            }
            y = Math.max(0.0, Math.min(CEILING, y));
            mob.ground = y == 0.0;
            delta = new Vec3(delta.x * DRAG, delta.y * DRAG, delta.z * DRAG);
            mob.setDeltaMovement(delta);
            position[0] = x;
            position[1] = y;
            position[2] = z;
            mob.moveTo(x, y, z);
            body.clientTick();
            LivingEntity target = mob.getTarget();
            MoveControl<?> move = mob.move();
            List<String> running = running(mob.goals(), GOALS);
            running.addAll(running(mob.targets(), TARGETS));
            out.println(
                seed + " " + tick + " " + bits(mob.getYRot()) + " " + bits(mob.getXRot()) + " " + bits(mob.yHeadRot) + " " + bits(mob.yBodyRot) + " "
                    + bits(mob.getSpeed()) + " " + bits(mob.zza) + " " + bits(mob.xxa) + " " + mob.jumpingNow() + " " + mob.idle() + " "
                    + MobShell.bits(move.getSpeedModifier()) + " " + move.hasWanted() + " " + MobShell.bits(delta.x) + " " + MobShell.bits(delta.y) + " "
                    + MobShell.bits(delta.z) + " " + MobShell.bits(x) + " " + MobShell.bits(y) + " " + MobShell.bits(z) + " " + mob.isSearchingForLand()
                    + " " + mob.using + " " + (target == null ? -1 : target.getId()) + " " + String.join(",", running) + " | "
                    + String.join(";", mob.events)
            );
            mob.events.clear();
        }
    }
}
