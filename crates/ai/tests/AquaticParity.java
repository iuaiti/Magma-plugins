import java.io.PrintStream;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import net.minecraft.core.Holder;
import net.minecraft.tags.FluidTags;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.material.Fluids;
import net.minecraft.SharedConstants;
import net.minecraft.server.Bootstrap;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.ai.goal.WrappedGoal;
import net.minecraft.world.phys.Vec3;

public class AquaticParity {
    static final String[] SQUID = {"move", "flee"};

    static String bits(float value) {
        return Integer.toString(Float.floatToRawIntBits(value));
    }

    static String bits(double value) {
        return Long.toString(Double.doubleToRawLongBits(value));
    }

    static String vector(Vec3 vector) {
        return bits(vector.x) + " " + bits(vector.y) + " " + bits(vector.z);
    }

    static double offset(RandomSource script, double spread) {
        return (script.nextDouble() - 0.5) * spread;
    }

    static float angle(RandomSource script) {
        return (script.nextFloat() - 0.5F) * 720.0F;
    }

    public static void main(String[] args) {
        PrintStream out = System.out;
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        for (Fluid water : List.of(Fluids.WATER)) {
            VillageShell.bind(water.builtInRegistryHolder(), Set.of(FluidTags.WATER));
        }
        int ticks = Integer.parseInt(args[1]);
        try {
            for (int index = 2; index < args.length; index++) {
                squid(out, Long.parseLong(args[index]), ticks);
            }
        } catch (RuntimeException error) {
            error.printStackTrace(System.err);
            throw error;
        }
    }

    static void change(RandomSource script, HarnessSquid squid, Watcher attacker) {
        switch (script.nextInt(12)) {
            case 0 -> squid.setTouchingWater(script.nextInt(4) != 0);
            case 1 -> squid.hurtBy = script.nextBoolean() ? attacker : null;
            case 2 -> attacker.moveTo(squid.getX() + offset(script, 24.0), squid.getY() + offset(script, 8.0), squid.getZ() + offset(script, 24.0));
            case 3 -> squid.levitation = script.nextInt(3) == 0 ? script.nextInt(3) : -1;
            case 4 -> squid.setDeltaMovement(offset(script, 0.4), offset(script, 0.4), offset(script, 0.4));
            case 5 -> squid.setIdle(script.nextInt(3) == 0 ? 150 : 0);
            case 6 -> squid.moveTo(offset(script, 16.0), 1.0 + script.nextDouble() * 4.0, offset(script, 16.0));
            case 7 -> squid.alive = script.nextInt(10) != 0;
            default -> {
            }
        }
    }

    static void squid(PrintStream out, long seed, int ticks) {
        RandomSource script = RandomSource.create(seed);
        MobShell.Shell level = MobShell.level(true);
        level.flooded = true;
        HarnessSquid squid = HarnessSquid.create(level, RandomSource.create(seed + 1), 7);
        squid.moveTo(0.5, 3.0, 0.5);
        squid.setYRot(angle(script));
        squid.yHeadRot = angle(script);
        squid.yBodyRot = angle(script);
        MobShell.set(squid, net.minecraft.world.entity.animal.squid.Squid.class, "tentacleSpeed", 0.1F + script.nextFloat() * 0.1F);
        squid.setTouchingWater(true);
        Watcher attacker = Watcher.create(level, 20);
        attacker.moveTo(offset(script, 20.0), 3.0, offset(script, 20.0));
        for (int tick = 0; tick < ticks; tick++) {
            change(script, squid, attacker);
            squid.tickCount++;
            squid.aiStep();
            List<String> running = new ArrayList<>();
            int index = 0;
            for (WrappedGoal goal : squid.goals().getAvailableGoals()) {
                if (goal.isRunning()) {
                    running.add(SQUID[index]);
                }
                index++;
            }
            out.println(
                seed + " " + tick + " " + bits(squid.getYRot()) + " " + bits(squid.getXRot()) + " " + bits(squid.yHeadRot) + " " + bits(squid.yBodyRot)
                    + " | " + vector(squid.getDeltaMovement()) + " | " + vector(squid.position()) + " | " + vector((Vec3) squid.field("movementVector"))
                    + " | " + bits(squid.tentacleMovement) + " " + bits((Float) squid.field("tentacleSpeed")) + " " + bits(squid.xBodyRot) + " "
                    + squid.idle() + " " + String.join(",", running) + " | " + String.join(";", squid.events)
            );
            squid.events.clear();
        }
    }
}
