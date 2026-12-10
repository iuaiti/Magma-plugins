import java.io.PrintStream;
import net.minecraft.SharedConstants;
import net.minecraft.server.Bootstrap;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.ai.control.BodyRotationControl;
import net.minecraft.world.entity.ai.control.FlyingMoveControl;
import net.minecraft.world.entity.ai.control.StandardLookControl;
import net.minecraft.world.entity.ai.control.SmoothSwimmingLookControl;
import net.minecraft.world.entity.ai.control.SmoothSwimmingMoveControl;
import net.minecraft.world.phys.Vec3;

public class SteeringParity {
    static final int STYLES = 4;

    static String bits(float value) {
        return Integer.toString(Float.floatToRawIntBits(value));
    }

    static float angle(RandomSource script) {
        return (script.nextFloat() - 0.5F) * 720.0F;
    }

    public static void main(String[] args) {
        PrintStream out = System.out;
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        int ticks = Integer.parseInt(args[0]);
        for (int index = 1; index < args.length; index++) {
            for (int style = 0; style < STYLES; style++) {
                run(out, Long.parseLong(args[index]), style, ticks);
            }
        }
    }

    static void steer(HarnessPig mob, int style) {
        switch (style) {
            case 0 -> mob.steer(new FlyingMoveControl<>(mob, 10, false), new StandardLookControl(mob));
            case 1 -> mob.steer(new FlyingMoveControl<>(mob, 20, true), new StandardLookControl(mob));
            case 2 -> mob.steer(new SmoothSwimmingMoveControl<>(mob, 85, 10, 0.02F, 0.1F, true), new SmoothSwimmingLookControl(mob, 10));
            default -> mob.steer(new SmoothSwimmingMoveControl<>(mob, 85, 10, 0.5F, 0.1F, false), new SmoothSwimmingLookControl(mob, 20));
        }
    }

    static void run(PrintStream out, long seed, int style, int ticks) {
        RandomSource script = RandomSource.create(seed);
        HarnessPig mob = MobShell.mob(MobShell.level(false), seed, 0);
        steer(mob, style);
        mob.setDeltaMovement(Vec3.ZERO);
        mob.flyingSpeed = 0.4;
        BodyRotationControl body = new BodyRotationControl(mob);
        mob.setYRot(angle(script));
        mob.yHeadRot = angle(script);
        mob.yBodyRot = angle(script);
        double x = 0.5;
        double y = 0.0;
        double z = 0.5;
        for (int tick = 0; tick < ticks; tick++) {
            mob.xo = x;
            mob.yo = y;
            mob.zo = z;
            switch (script.nextInt(14)) {
                case 0 -> mob.look().setLookAt(
                    x + (script.nextDouble() - 0.5) * 16.0, mob.getEyeY() + (script.nextDouble() - 0.5) * 4.0, z + (script.nextDouble() - 0.5) * 16.0
                );
                case 1 -> mob.look().setLookAt(
                    x + (script.nextDouble() - 0.5) * 16.0,
                    mob.getEyeY() + (script.nextDouble() - 0.5) * 4.0,
                    z + (script.nextDouble() - 0.5) * 16.0,
                    script.nextFloat() * 30.0F,
                    script.nextFloat() * 90.0F
                );
                case 2, 3 -> mob.move().setWantedPosition(
                    x + (script.nextDouble() - 0.5) * 10.0, y + (script.nextDouble() - 0.5) * 6.0, z + (script.nextDouble() - 0.5) * 10.0, 0.5 + script.nextDouble()
                );
                case 4 -> mob.move().strafe(script.nextFloat() * 2.0F - 1.0F, script.nextFloat() * 2.0F - 1.0F);
                case 5 -> mob.navigation.navigating = script.nextBoolean();
                case 6 -> mob.ground = script.nextBoolean();
                case 7 -> mob.move().setWantedPosition(x, y, z, 1.0);
                case 8 -> mob.look().setLookAt(x, mob.getEyeY(), z);
                case 9 -> mob.water = script.nextInt(3) != 0;
                case 10 -> mob.move().setWait();
                case 11 -> mob.setDeltaMovement(Vec3.ZERO);
                default -> {
                }
            }
            mob.move().tick();
            mob.look().tick();
            mob.jump().tick();
            if (script.nextInt(3) != 0) {
                x += (script.nextDouble() - 0.5) * 0.4;
                z += (script.nextDouble() - 0.5) * 0.4;
            }
            y += (script.nextDouble() - 0.5) * 0.3;
            mob.moveTo(x, y, z);
            body.clientTick();
            Vec3 delta = mob.getDeltaMovement();
            out.println(
                seed + " " + style + " " + tick + " " + bits(mob.getYRot()) + " " + bits(mob.getXRot()) + " " + bits(mob.yHeadRot) + " " + bits(mob.yBodyRot)
                    + " " + bits(mob.getSpeed()) + " " + bits(mob.zza) + " " + bits(mob.xxa) + " " + bits(mob.yya) + " " + mob.jumpingNow() + " "
                    + mob.isNoGravity() + " " + MobShell.bits(delta.x) + " " + MobShell.bits(delta.y) + " " + MobShell.bits(delta.z)
            );
        }
    }
}
