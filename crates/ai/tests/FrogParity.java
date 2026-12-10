import com.google.common.collect.ImmutableList;
import com.mojang.datafixers.util.Pair;
import java.io.PrintStream;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import java.util.UUID;
import net.minecraft.SharedConstants;
import net.minecraft.server.Bootstrap;
import net.minecraft.tags.BlockTags;
import net.minecraft.tags.EntityTypeTags;
import net.minecraft.tags.FluidTags;
import net.minecraft.tags.ItemTags;
import net.minecraft.tags.TagKey;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.material.Fluids;
import net.minecraft.util.RandomSource;
import net.minecraft.util.Unit;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.ai.ActivityData;
import net.minecraft.world.entity.ai.Brain;
import net.minecraft.world.entity.ai.behavior.BehaviorControl;
import net.minecraft.world.entity.ai.behavior.GateBehavior;
import net.minecraft.world.entity.ai.control.BodyRotationControl;
import net.minecraft.world.entity.ai.memory.MemoryModuleType;
import net.minecraft.world.entity.ai.sensing.Sensing;
import net.minecraft.world.entity.ai.sensing.SensorType;
import net.minecraft.world.entity.animal.frog.Frog;
import net.minecraft.world.entity.animal.frog.FrogAi;
import net.minecraft.world.entity.schedule.Activity;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.pathfinder.PathType;
import net.minecraft.world.phys.Vec3;

public class FrogParity {
    public static void main(String[] args) throws Exception {
        PrintStream out = System.out;
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        int ticks = Integer.parseInt(args[0]);
        try {
            bindTags();
            for (int index = 1; index < args.length; index++) {
                run(out, Long.parseLong(args[index]), ticks);
            }
        } catch (Throwable error) {
            for (Throwable cause = error; cause != null; cause = cause.getCause()) {
                out.println("failure " + cause);
                for (StackTraceElement element : cause.getStackTrace()) {
                    out.println("failure   " + element);
                }
            }
            System.exit(1);
        }
    }

    static void bindTags() throws ReflectiveOperationException {
        RabbitGoalParity.bind(Blocks.LILY_PAD.builtInRegistryHolder(), Set.of(BlockTags.FROG_PREFER_JUMP_TO));
        RabbitGoalParity.bind(Items.SLIME_BALL.builtInRegistryHolder(), Set.of(ItemTags.FROG_FOOD));
        RabbitGoalParity.bind(EntityTypes.SLIME.builtInRegistryHolder(), Set.of(EntityTypeTags.FROG_FOOD));
        Set<TagKey<Fluid>> water = Set.of(FluidTags.WATER, FluidTags.FROG_TRIES_TO_FIND_LAND_NEAR, FluidTags.SUPPORTS_FROGSPAWN);
        RabbitGoalParity.bind(Fluids.WATER.builtInRegistryHolder(), water);
    }

    @SuppressWarnings("unchecked")
    static List<ActivityData<Frog>> activities(RandomSource script) throws ReflectiveOperationException {
        Method method = FrogAi.class.getDeclaredMethod("getActivities");
        method.setAccessible(true);
        List<ActivityData<Frog>> activities = (List<ActivityData<Frog>>) method.invoke(null);
        for (ActivityData<Frog> data : activities) {
            for (Pair<Integer, ? extends BehaviorControl<? super Frog>> pair : data.behaviorPriorityPairs()) {
                if (pair.getSecond() instanceof GateBehavior<?> gate) {
                    BehaviorParity.reseed(script, gate);
                }
            }
        }
        return activities;
    }

    static HarnessFrog frog(MobShell.Shell level, long seed) throws ReflectiveOperationException {
        HarnessFrog mob = MobShell.allocate(HarnessFrog.class);
        MobShell.body(mob, level, 7);
        mob.random = RandomSource.create(seed);
        mob.events = new ArrayList<>();
        mob.navigation = MobShell.navigation(level, mob, mob.events);
        mob.speedAttribute = 0.25;
        mob.pose = net.minecraft.world.entity.Pose.STANDING;
        mob.tongue = -1;
        mob.step = 0.6F;
        mob.clearHome();
        mob.moveTo(0.5, 0.0, 0.5);
        mob.install();
        level.entities.add(mob);
        MobShell.set(mob, Entity.class, "type", EntityTypes.FROG);
        MobShell.set(mob, Entity.class, "passengers", ImmutableList.of());
        MobShell.set(mob, Entity.class, "random", mob.random);
        mob.setPathfindingMalus(PathType.WATER, 4.0F);
        mob.setPathfindingMalus(PathType.DROP_DOWN, -1.0F);
        return mob;
    }

    static void change(RandomSource script, HarnessFrog mob, Brain<HarnessFrog> brain, HarnessPig[] pigs, Watcher[] players) {
        switch (script.nextInt(18)) {
            case 0 -> mob.ground = script.nextInt(3) != 0;
            case 1 -> {
                mob.water = script.nextInt(3) == 0;
                mob.moveTo(mob.getX(), mob.water ? -1.0 : 0.0, mob.getZ());
            }
            case 2 -> {
                if (script.nextInt(3) == 0) {
                    brain.eraseMemory(MemoryModuleType.LONG_JUMP_COOLDOWN_TICKS);
                }
            }
            case 3, 4 -> {
                HarnessPig pig = pigs[script.nextInt(3)];
                pig.moveTo(mob.getX() + BehaviorParity.offset(script, 6.0), 0.0, mob.getZ() + BehaviorParity.offset(script, 6.0));
            }
            case 5 -> pigs[script.nextInt(3)].alive = script.nextInt(5) != 0;
            case 6 -> mob.navigation.unreachable = !script.nextBoolean();
            case 7 -> {
                if (script.nextInt(4) == 0) {
                    brain.setMemory(MemoryModuleType.IS_PREGNANT, Unit.INSTANCE);
                }
            }
            case 8 -> mob.inLove = script.nextInt(5) == 0;
            case 9 -> players[script.nextInt(2)].main = script.nextInt(4) == 0 ? FarmGoalParity.stack(Items.SLIME_BALL) : ItemStack.EMPTY;
            case 10 -> {
                Watcher watcher = players[script.nextInt(2)];
                watcher.moveTo(watcher.getX() + BehaviorParity.offset(script, 4.0), 0.0, watcher.getZ() + BehaviorParity.offset(script, 4.0));
            }
            case 11 -> {
                if (script.nextInt(4) == 0) {
                    brain.setMemory(MemoryModuleType.IS_PANICKING, true);
                }
            }
            case 12 -> brain.eraseMemory(MemoryModuleType.WALK_TARGET);
            case 13 -> mob.jumpBoost = script.nextInt(3) == 0 ? 0.2F : 0.0F;
            case 14 -> {
                if (script.nextInt(3) == 0) {
                    brain.eraseMemory(MemoryModuleType.ATTACK_TARGET);
                }
            }
            case 15 -> mob.moveTo(mob.getX() + BehaviorParity.offset(script, 2.0), mob.getY(), mob.getZ() + BehaviorParity.offset(script, 2.0));
            default -> {
            }
        }
    }

    static String unreachable(Brain<HarnessFrog> brain) {
        List<String> ids = new ArrayList<>();
        for (UUID uuid : brain.getMemory(MemoryModuleType.UNREACHABLE_TONGUE_TARGETS).orElse(List.of())) {
            ids.add(String.valueOf(uuid.getLeastSignificantBits()));
        }
        return String.join(",", ids);
    }

    @SuppressWarnings("unchecked")
    static String frogged(HarnessFrog mob, Brain<HarnessFrog> brain, HarnessPig[] pigs) {
        Brain<HarnessPig> raw = (Brain<HarnessPig>) (Object) brain;
        StringBuilder line = new StringBuilder();
        line.append(" jumpcool=").append(BehaviorParity.memory(raw, MemoryModuleType.LONG_JUMP_COOLDOWN_TICKS).map(String::valueOf).orElse("-"));
        line.append(" mid=").append(BehaviorParity.memory(raw, MemoryModuleType.LONG_JUMP_MID_JUMP).map(String::valueOf).orElse("-"));
        line.append(" pregnant=").append(brain.hasMemoryValue(MemoryModuleType.IS_PREGNANT));
        line.append(" attackable=").append(BehaviorParity.memory(raw, MemoryModuleType.NEAREST_ATTACKABLE).map(target -> String.valueOf(target.getId())).orElse("-"));
        line.append(" unreachable=").append(unreachable(brain));
        line.append(" active=").append(brain.getActiveNonCoreActivity().map(Activity::getName).orElse("-"));
        line.append(" pose=").append(mob.pose);
        line.append(" tongue=").append(mob.tongue);
        line.append(" delta=").append(LeapParity.vector(mob.getDeltaMovement()));
        for (HarnessPig pig : pigs) {
            line.append(" pig=").append(LeapParity.vector(pig.getDeltaMovement()));
        }
        return line.toString();
    }

    @SuppressWarnings("unchecked")
    static void run(PrintStream out, long seed, int ticks) throws ReflectiveOperationException {
        RandomSource script = RandomSource.create(seed);
        LeapParity.seedShuffle(seed + 5);
        MobShell.Shell level = MobShell.level(true);
        level.pond = true;
        MobShell.set(level, net.minecraft.world.level.Level.class, "random", RandomSource.create(seed + 2));
        HarnessFrog mob = frog(level, seed + 1);
        mob.navigation.script = script;
        mob.navigation.reportsPath = true;
        mob.navigation.tongues = true;
        mob.ground = true;
        mob.setDeltaMovement(Vec3.ZERO);
        mob.setYRot(BehaviorParity.angle(script));
        mob.yHeadRot = BehaviorParity.angle(script);
        mob.yBodyRot = BehaviorParity.angle(script);
        HarnessPig[] pigs = new HarnessPig[3];
        for (int index = 0; index < pigs.length; index++) {
            HarnessPig pig = MobShell.mob(level, seed + 2 + index, 10 + index);
            MobShell.set(pig, Entity.class, "type", index == 0 ? EntityTypes.SLIME : EntityTypes.PIG);
            MobShell.set(pig, Entity.class, "uuid", new UUID(0L, 10L + index));
            MobShell.set(pig, LivingEntity.class, "brain", new Brain<>());
            pig.setDeltaMovement(Vec3.ZERO);
            pig.moveTo(BehaviorParity.offset(script, 12.0), 0.0, BehaviorParity.offset(script, 12.0));
            pigs[index] = pig;
        }
        Watcher[] players = new Watcher[2];
        for (int index = 0; index < players.length; index++) {
            Watcher watcher = Watcher.create(level, 20 + index);
            watcher.moveTo(BehaviorParity.offset(script, 20.0), 0.0, BehaviorParity.offset(script, 20.0));
            level.entities.add(watcher);
            players[index] = watcher;
        }
        List<ActivityData<Frog>> activities = activities(script);
        Brain.Provider<Frog> provider = Brain.provider(
            List.of(SensorType.NEAREST_LIVING_ENTITIES, SensorType.HURT_BY, SensorType.FROG_ATTACKABLES, SensorType.FROG_TEMPTATIONS, SensorType.IS_IN_WATER),
            body -> activities
        );
        Brain<HarnessFrog> brain = (Brain<HarnessFrog>) (Object) provider.makeBrain(mob, Brain.Packed.EMPTY);
        MobShell.set(mob, LivingEntity.class, "brain", brain);
        brain.setMemory(MemoryModuleType.LONG_JUMP_COOLDOWN_TICKS, script.nextInt(40));
        BodyRotationControl body = new BodyRotationControl(mob);
        for (int tick = 0; tick < ticks; tick++) {
            level.time = tick;
            change(script, mob, brain, pigs, players);
            mob.tickCount++;
            mob.xo = mob.getX();
            mob.yo = mob.getY();
            mob.zo = mob.getZ();
            mob.think();
            if (mob.zza != 0.0F) {
                mob.moveTo(mob.getX() + BehaviorParity.offset(script, 0.3), mob.getY(), mob.getZ() + BehaviorParity.offset(script, 0.3));
            }
            body.clientTick();
            out.println(
                seed + " " + tick + " " + BehaviorParity.bits(mob.getYRot()) + " " + BehaviorParity.bits(mob.getXRot()) + " " + BehaviorParity.bits(mob.yHeadRot)
                    + " " + BehaviorParity.bits(mob.yBodyRot) + " " + BehaviorParity.bits(mob.getSpeed()) + " " + BehaviorParity.bits(mob.zza) + " "
                    + mob.jumpingNow() + BehaviorParity.memories((Brain<HarnessPig>) (Object) brain) + frogged(mob, brain, pigs) + " | " + String.join(";", mob.events)
            );
            mob.events.clear();
        }
    }
}
