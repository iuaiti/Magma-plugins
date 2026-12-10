import java.io.PrintStream;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import net.minecraft.SharedConstants;
import net.minecraft.core.Holder;
import net.minecraft.server.Bootstrap;
import net.minecraft.tags.FluidTags;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.ai.control.BodyRotationControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.goal.WrappedGoal;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.material.Fluids;
import net.minecraft.world.phys.Vec3;

public class DolphinGoalParity {
    static final String[] GOALS = {"breathAir", "findLiquid", "swimWithPlayer", "swim", "lookAround", "lookAtPlayer", "jump", "ridden"};

    static String bits(float value) {
        return Integer.toString(Float.floatToRawIntBits(value));
    }

    static float angle(RandomSource script) {
        return (script.nextFloat() - 0.5F) * 720.0F;
    }

    static double offset(RandomSource script, double spread) {
        return (script.nextDouble() - 0.5) * spread;
    }

    public static void main(String[] args) {
        PrintStream out = System.out;
        PrintStream err = System.err;
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        int ticks = Integer.parseInt(args[0]);
        try {
            for (var water : List.of(Fluids.WATER)) {
                VillageShell.bind(water.builtInRegistryHolder(), Set.of(FluidTags.WATER, FluidTags.DOLPHIN_TRIES_TO_FIND));
            }
            for (int index = 1; index < args.length; index++) {
                run(out, Long.parseLong(args[index]), ticks);
            }
        } catch (Throwable error) {
            err.println("failure " + error.getClass().getName() + " " + error.getMessage());
            for (StackTraceElement frame : error.getStackTrace()) {
                err.println("  " + frame);
            }
            throw error;
        }
    }

    static void change(RandomSource script, HarnessDolphin mob, Watcher[] players, HarnessPig[] boats, HarnessMonster monster) {
        switch (script.nextInt(20)) {
            case 0, 1 -> {
                Watcher watcher = players[script.nextInt(2)];
                watcher.moveTo(watcher.getX() + offset(script, 6.0), script.nextInt(8), watcher.getZ() + offset(script, 6.0));
            }
            case 2 -> players[script.nextInt(2)].swimming = script.nextInt(3) != 0;
            case 3 -> players[script.nextInt(2)].spectator = script.nextInt(6) == 0;
            case 4 -> players[script.nextInt(2)].visibility = script.nextBoolean() ? 1.0 : 0.3;
            case 5 -> players[script.nextInt(2)].alive = script.nextInt(6) != 0;
            case 6 -> {
                Watcher watcher = players[script.nextInt(2)];
                watcher.creative = script.nextInt(5) == 0;
                watcher.getAbilities().invulnerable = watcher.creative;
            }
            case 7 -> mob.setTarget(script.nextInt(3) == 0 ? null : players[script.nextInt(2)]);
            case 8 -> mob.setAirSupply(script.nextInt(4) == 0 ? script.nextInt(300) : 4800);
            case 9 -> mob.ground = script.nextInt(4) == 0;
            case 10 -> mob.water = script.nextInt(5) != 0;
            case 11 -> mob.eyeWater = script.nextInt(5) != 0;
            case 12 -> mob.setDeltaMovement(Vec3.ZERO);
            case 13 -> mob.moveTo(mob.getX(), 1 + script.nextInt(7), mob.getZ());
            case 14 -> mob.setXRot((script.nextFloat() - 0.5F) * 40.0F);
            case 15 -> mob.setNoActionTime(0);
            case 16 -> boats[script.nextInt(2)].moveTo(mob.getX() + offset(script, 14.0), 2 + script.nextInt(5), mob.getZ() + offset(script, 14.0));
            case 17 -> {
                HarnessPig boat = boats[script.nextInt(2)];
                boat.rider = script.nextInt(3) == 0 ? null : players[script.nextInt(2)];
            }
            case 18 -> {
                Watcher watcher = players[script.nextInt(2)];
                watcher.seat = script.nextInt(4) != 0 ? boats[0] : null;
                watcher.moved(script.nextBoolean() ? new Vec3(offset(script, 0.4), 0.0, offset(script, 0.4)) : Vec3.ZERO);
                watcher.setYRot(angle(script));
            }
            case 19 -> mob.setLastHurtByMob(script.nextBoolean() ? players[script.nextInt(2)] : monster);
            default -> {
            }
        }
    }

    static List<String> running(HarnessDolphin mob) {
        List<String> running = new ArrayList<>();
        int index = 0;
        for (WrappedGoal goal : mob.goals().getAvailableGoals()) {
            if (goal.isRunning()) {
                running.add(GOALS[index]);
            }
            index++;
        }
        for (WrappedGoal goal : mob.targets().getAvailableGoals()) {
            if (goal.isRunning()) {
                running.add("hurtBy");
            }
        }
        return running;
    }

    static void run(PrintStream out, long seed, int ticks) {
        RandomSource script = RandomSource.create(seed);
        MobShell.Shell level = MobShell.level(false);
        level.flooded = true;
        MobShell.set(level, Level.class, "random", RandomSource.create(seed + 3));
        HarnessDolphin mob = HarnessDolphin.create(level, seed + 1, 7, script);
        mob.water = true;
        mob.eyeWater = true;
        mob.setAirSupply(4800);
        mob.setYRot(angle(script));
        mob.yHeadRot = angle(script);
        mob.yBodyRot = angle(script);
        Watcher[] players = new Watcher[2];
        for (int index = 0; index < players.length; index++) {
            Watcher watcher = Watcher.create(level, 20 + index);
            watcher.moveTo(offset(script, 16.0), 3.0, offset(script, 16.0));
            watcher.swimming = true;
            players[index] = watcher;
        }
        HarnessPig[] boats = new HarnessPig[2];
        for (int index = 0; index < boats.length; index++) {
            boats[index] = MobShell.mob(level, seed + 10 + index, 40 + index);
            boats[index].moveTo(offset(script, 14.0), 3.0, offset(script, 14.0));
        }
        HarnessMonster monster = HarnessMonster.create(level, 50, offset(script, 12.0), offset(script, 12.0));
        mob.install();
        BodyRotationControl body = new BodyRotationControl(mob);
        double x = 0.5;
        double z = 0.5;
        for (int tick = 0; tick < ticks; tick++) {
            change(script, mob, players, boats, monster);
            level.time++;
            mob.tickCount++;
            double y = mob.getY();
            mob.xo = x;
            mob.yo = y;
            mob.zo = z;
            mob.think();
            if (mob.getSpeed() != 0.0F) {
                if (mob.navigation.navigating) {
                    x += (mob.navigation.target.x - x) * 0.25;
                    z += (mob.navigation.target.z - z) * 0.25;
                }
                x += offset(script, 0.3);
                z += offset(script, 0.3);
                mob.moveTo(x, y, z);
            }
            body.clientTick();
            LivingEntity target = mob.getTarget();
            MoveControl<?> move = mob.getMoveControl();
            Vec3 delta = mob.getDeltaMovement();
            out.println(
                seed + " " + tick + " " + bits(mob.getYRot()) + " " + bits(mob.getXRot()) + " " + bits(mob.yHeadRot) + " " + bits(mob.yBodyRot) + " "
                    + bits(mob.getSpeed()) + " " + bits(mob.zza) + " " + bits(mob.xxa) + " " + bits(mob.yya) + " " + mob.jumpingNow() + " " + mob.idle()
                    + " " + (target == null ? -1 : target.getId()) + " " + MobShell.bits(mob.getY()) + " " + MobShell.bits(move.getSpeedModifier()) + " " + move.hasWanted() + " "
                    + MobShell.bits(delta.x) + " " + MobShell.bits(delta.y) + " " + MobShell.bits(delta.z) + " " + String.join(",", running(mob))
                    + " | " + String.join(";", mob.events)
            );
            mob.events.clear();
        }
    }
}
