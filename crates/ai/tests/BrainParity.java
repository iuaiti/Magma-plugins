import com.google.common.collect.ImmutableList;
import com.mojang.datafixers.util.Pair;
import java.io.PrintStream;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import net.minecraft.SharedConstants;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.ai.Brain;
import net.minecraft.world.entity.ai.behavior.Behavior;
import net.minecraft.world.entity.ai.behavior.BehaviorControl;
import net.minecraft.world.entity.ai.behavior.DoNothing;
import net.minecraft.world.entity.ai.behavior.GateBehavior;
import net.minecraft.world.entity.ai.behavior.OneShot;
import net.minecraft.world.entity.ai.behavior.RunOne;
import net.minecraft.world.entity.ai.behavior.ShufflingList;
import net.minecraft.world.entity.ai.memory.MemoryModuleType;
import net.minecraft.world.entity.ai.memory.MemoryStatus;
import net.minecraft.world.entity.ai.sensing.Sensor;
import net.minecraft.world.entity.ai.sensing.SensorType;
import net.minecraft.world.entity.animal.pig.Pig;
import net.minecraft.world.entity.schedule.Activity;

public class BrainParity {
    static RandomSource script;
    static PrintStream out = System.out;
    static final PrintStream ERR = System.err;
    static long tick;
    static Brain<LivingEntity> brain;
    static int names;

    static MemoryModuleType<Integer>[] MEMORIES;
    static Activity[] ACTIVITIES;
    static SensorType<?>[] SENSOR_KEYS;

    @SuppressWarnings("unchecked")
    static void tables() {
        MEMORIES = new MemoryModuleType[] {
            MemoryModuleType.PLAY_DEAD_TICKS,
            MemoryModuleType.TEMPTATION_COOLDOWN_TICKS,
            MemoryModuleType.GAZE_COOLDOWN_TICKS,
            MemoryModuleType.RAM_COOLDOWN_TICKS,
            MemoryModuleType.LONG_JUMP_COOLDOWN_TICKS,
            MemoryModuleType.ITEM_PICKUP_COOLDOWN_TICKS
        };
        ACTIVITIES = new Activity[] {
            Activity.CORE, Activity.IDLE, Activity.WORK, Activity.PLAY, Activity.REST, Activity.MEET,
            Activity.PANIC, Activity.RAID, Activity.PRE_RAID, Activity.HIDE, Activity.FIGHT, Activity.AVOID
        };
        SENSOR_KEYS = new SensorType<?>[] {SensorType.DUMMY, SensorType.NEAREST_ITEMS, SensorType.NEAREST_PLAYERS};
    }

    static void say(String name, String event) {
        out.println(tick + " " + name + " " + event);
    }

    static MemoryModuleType<Integer> memory() {
        return MEMORIES[script.nextInt(MEMORIES.length)];
    }

    static Map<MemoryModuleType<?>, MemoryStatus> conditions() {
        Map<MemoryModuleType<?>, MemoryStatus> conditions = new HashMap<>();
        int count = script.nextInt(3);
        for (int index = 0; index < count; index++) {
            MemoryModuleType<Integer> type = memory();
            conditions.put(type, MemoryStatus.values()[script.nextInt(3)]);
        }
        return conditions;
    }

    static void maybeSet(String name) {
        if (script.nextInt(4) == 0) {
            MemoryModuleType<Integer> type = memory();
            int value = script.nextInt(100);
            int ttl = script.nextInt(10);
            say(name, "sets " + type + " " + value + " " + ttl);
            brain.setMemoryWithExpiry(type, value, ttl);
        }
    }

    static class Scripted extends Behavior<LivingEntity> {
        final String name;

        Scripted(String name, Map<MemoryModuleType<?>, MemoryStatus> entry, int min, int max) {
            super(entry, min, max);
            this.name = name;
        }

        @Override
        protected boolean checkExtraStartConditions(ServerLevel level, LivingEntity body) {
            boolean result = script.nextInt(3) != 0;
            say(this.name, "extra " + result);
            return result;
        }

        @Override
        protected void start(ServerLevel level, LivingEntity body, long timestamp) {
            say(this.name, "start");
            maybeSet(this.name);
        }

        @Override
        protected boolean canStillUse(ServerLevel level, LivingEntity body, long timestamp) {
            boolean result = script.nextInt(6) != 0;
            say(this.name, "still " + result);
            return result;
        }

        @Override
        protected void tick(ServerLevel level, LivingEntity body, long timestamp) {
            say(this.name, "tick");
        }

        @Override
        protected void stop(ServerLevel level, LivingEntity body, long timestamp) {
            say(this.name, "stop");
            if (script.nextInt(4) == 0) {
                MemoryModuleType<Integer> type = memory();
                say(this.name, "erases " + type);
                brain.eraseMemory(type);
            }
        }
    }

    static class Shot extends OneShot<LivingEntity> {
        final String name;
        final Map<MemoryModuleType<?>, MemoryStatus> conditions;

        Shot(String name, Map<MemoryModuleType<?>, MemoryStatus> conditions) {
            this.name = name;
            this.conditions = conditions;
        }

        @Override
        public Set<MemoryModuleType<?>> getRequiredMemories() {
            return this.conditions.keySet();
        }

        @Override
        public boolean trigger(ServerLevel level, LivingEntity body, long timestamp) {
            for (Map.Entry<MemoryModuleType<?>, MemoryStatus> entry : this.conditions.entrySet()) {
                if (!brain.checkMemory(entry.getKey(), entry.getValue())) {
                    return false;
                }
            }
            boolean result = script.nextInt(2) == 0;
            say(this.name, "fires " + result);
            if (result) {
                maybeSet(this.name);
            }
            return result;
        }
    }

    static class Scanner extends Sensor<LivingEntity> {
        final String name;
        final MemoryModuleType<Integer> type;

        Scanner(String name, int scanRate, MemoryModuleType<Integer> type) {
            super(scanRate);
            this.name = name;
            this.type = type;
        }

        @Override
        protected void doTick(ServerLevel level, LivingEntity body) {
            int action = script.nextInt(3);
            say(this.name, "senses " + action);
            if (action == 0) {
                brain.setMemory(this.type, script.nextInt(100));
            } else if (action == 1) {
                int value = script.nextInt(100);
                brain.setMemoryWithExpiry(this.type, value, script.nextInt(8));
            } else {
                brain.eraseMemory(this.type);
            }
        }

        @Override
        public Set<MemoryModuleType<?>> requires() {
            return Set.of(this.type);
        }
    }

    static Scripted scripted() {
        Map<MemoryModuleType<?>, MemoryStatus> entry = conditions();
        int min = 1 + script.nextInt(5);
        int max = min + script.nextInt(5);
        return new Scripted("b" + names++, entry, min, max);
    }

    static List<Pair<? extends BehaviorControl<? super LivingEntity>, Integer>> members() {
        List<Pair<? extends BehaviorControl<? super LivingEntity>, Integer>> members = new ArrayList<>();
        int count = 2 + script.nextInt(2);
        for (int index = 0; index < count; index++) {
            Scripted member = scripted();
            members.add(Pair.of(member, 1 + script.nextInt(3)));
        }
        return members;
    }

    static void reseed(GateBehavior<LivingEntity> gate) throws ReflectiveOperationException {
        Field list = GateBehavior.class.getDeclaredField("behaviors");
        list.setAccessible(true);
        Field random = ShufflingList.class.getDeclaredField("random");
        random.setAccessible(true);
        random.set(list.get(gate), RandomSource.create(script.nextLong()));
    }

    static BehaviorControl<LivingEntity> behavior() throws ReflectiveOperationException {
        int kind = script.nextInt(10);
        if (kind < 5) {
            return scripted();
        }
        if (kind < 7) {
            return new Shot("o" + names++, conditions());
        }
        if (kind == 7) {
            RunOne<LivingEntity> gate = new RunOne<>(conditions(), members());
            reseed(gate);
            return gate;
        }
        if (kind == 8) {
            Map<MemoryModuleType<?>, MemoryStatus> entry = conditions();
            Set<MemoryModuleType<?>> erased = new HashSet<>();
            if (script.nextBoolean()) {
                erased.add(memory());
            }
            GateBehavior.OrderPolicy order = GateBehavior.OrderPolicy.values()[script.nextInt(2)];
            GateBehavior.RunningPolicy running = GateBehavior.RunningPolicy.values()[script.nextInt(2)];
            GateBehavior<LivingEntity> gate = new GateBehavior<>(entry, erased, order, running, members());
            reseed(gate);
            return gate;
        }
        int min = script.nextInt(4);
        return (BehaviorControl) new DoNothing(min, min + script.nextInt(4));
    }

    static void set(Object target, Class<?> owner, String name, Object value) throws ReflectiveOperationException {
        Field field = owner.getDeclaredField(name);
        field.setAccessible(true);
        field.set(target, value);
    }

    static void report() {
        StringBuilder line = new StringBuilder(tick + " state " + brain.getActiveNonCoreActivity().map(Activity::getName).orElse("none"));
        for (MemoryModuleType<Integer> type : MEMORIES) {
            Optional<Integer> value = brain.getMemoryInternal(type);
            if (value == null) {
                line.append(" unregistered");
            } else if (value.isEmpty()) {
                line.append(" -");
            } else {
                long ttl = brain.getTimeUntilExpiry(type);
                line.append(" ").append(value.get()).append(ttl == Long.MAX_VALUE ? "" : "/" + ttl);
            }
        }
        out.println(line);
    }

    @SuppressWarnings("unchecked")
    public static void main(String[] args) throws Exception {
        try {
            run(args);
        } catch (Throwable error) {
            for (Throwable cause = error; cause != null; cause = cause.getCause()) {
                ERR.println("ERROR " + cause.getClass().getName());
                for (StackTraceElement element : cause.getStackTrace()) {
                    ERR.println("  " + element);
                }
            }
            System.exit(1);
        }
    }

    @SuppressWarnings("unchecked")
    static void run(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        tables();
        int ticks = Integer.parseInt(args[0]);
        for (int index = 1; index < args.length; index++) {
            long seed = Long.parseLong(args[index]);
            out.println("seed " + seed);
            names = 0;
            simulate(seed, ticks);
        }
    }

    @SuppressWarnings("unchecked")
    static void simulate(long seed, int ticks) throws Exception {
        script = RandomSource.create(seed);
        sun.misc.Unsafe unsafe = MobShellAccess.unsafe();
        Shell level = (Shell) unsafe.allocateInstance(Shell.class);
        set(level, net.minecraft.world.level.Level.class, "random", RandomSource.create(seed + 2));
        Pig body = (Pig) unsafe.allocateInstance(Pig.class);
        set(body, Entity.class, "level", level);
        set(body, LivingEntity.class, "attributes", new net.minecraft.world.entity.ai.attributes.AttributeMap(Pig.createAttributes().build()));
        brain = new Brain<>();
        set(body, LivingEntity.class, "brain", brain);
        Field sensorsField = Brain.class.getDeclaredField("sensors");
        sensorsField.setAccessible(true);
        Map<SensorType<?>, Sensor<?>> sensors = (Map<SensorType<?>, Sensor<?>>) sensorsField.get(brain);
        Method register = Brain.class.getDeclaredMethod("registerMemory", MemoryModuleType.class);
        register.setAccessible(true);
        RandomSource bodyRandom = RandomSource.create(seed + 1);
        int sensorCount = 1 + script.nextInt(3);
        for (int index = 0; index < sensorCount; index++) {
            int rate = 1 + script.nextInt(25);
            Scanner scanner = new Scanner("s" + index, rate, memory());
            scanner.randomlyDelayStart(bodyRandom);
            sensors.put(SENSOR_KEYS[index], scanner);
            register.invoke(brain, scanner.type);
        }
        int activityCount = 2 + script.nextInt(4);
        for (int index = 0; index < activityCount; index++) {
            Activity activity = ACTIVITIES[script.nextInt(ACTIVITIES.length)];
            Set<Pair<MemoryModuleType<?>, MemoryStatus>> requirements = new HashSet<>();
            if (script.nextInt(3) == 0) {
                conditions().forEach((type, status) -> requirements.add(Pair.of(type, status)));
            }
            Set<MemoryModuleType<?>> erased = new HashSet<>();
            if (script.nextInt(3) == 0) {
                erased.add(memory());
            }
            ImmutableList.Builder<Pair<Integer, BehaviorControl<? super LivingEntity>>> behaviors = ImmutableList.builder();
            int count = 1 + script.nextInt(4);
            for (int member = 0; member < count; member++) {
                int priority = script.nextInt(4);
                behaviors.add(Pair.of(priority, behavior()));
            }
            out.println("activity " + activity.getName());
            brain.addActivity(activity, behaviors.build(), requirements, erased);
        }
        for (tick = 0; tick < ticks; tick++) {
            level.time = tick;
            int action = script.nextInt(8);
            if (action == 0) {
                brain.setMemory(memory(), script.nextInt(100));
            } else if (action == 1) {
                MemoryModuleType<Integer> type = memory();
                int value = script.nextInt(100);
                brain.setMemoryWithExpiry(type, value, script.nextInt(10));
            } else if (action == 2) {
                brain.eraseMemory(memory());
            } else if (action == 3) {
                brain.setActiveActivityIfPossible(ACTIVITIES[script.nextInt(ACTIVITIES.length)]);
            } else if (action == 4) {
                Activity first = ACTIVITIES[script.nextInt(ACTIVITIES.length)];
                Activity second = ACTIVITIES[script.nextInt(ACTIVITIES.length)];
                brain.setActiveActivityToFirstValid(List.of(first, second));
            } else if (action == 5 && script.nextInt(10) == 0) {
                out.println(tick + " stopAll");
                brain.stopAll(level, body);
            }
            brain.tick(level, body);
            report();
        }
    }

    static final class Shell extends ServerLevel {
        long time;

        Shell() {
            super(null, null, null, null, null, null, null, false);
        }

        @Override
        public long getGameTime() {
            return this.time;
        }
    }

    static final class MobShellAccess {
        static sun.misc.Unsafe unsafe() throws ReflectiveOperationException {
            Field field = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
            field.setAccessible(true);
            return (sun.misc.Unsafe) field.get(null);
        }
    }
}
