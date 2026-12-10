import java.io.PrintStream;
import java.lang.reflect.Field;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.function.Predicate;
import net.minecraft.SharedConstants;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.SectionPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.util.RandomSource;
import net.minecraft.util.datafix.DataFixers;
import net.minecraft.world.entity.ai.village.poi.PoiManager;
import net.minecraft.world.entity.ai.village.poi.PoiType;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.chunk.storage.ChunkIOErrorReporter;
import net.minecraft.world.level.chunk.storage.RegionStorageInfo;
import net.minecraft.world.level.chunk.storage.SectionStorage;

public class PoiParity {
    static final PrintStream OUT = System.out;
    static final PrintStream ERR = System.err;
    static final int[] TYPES = {0, 8, 13, 14, 18};
    static RandomSource script;
    static List<BlockPos> placed = new ArrayList<>();

    static int typeFor(BlockPos pos) {
        int x = SectionPos.blockToSectionCoord(pos.getX());
        int y = SectionPos.blockToSectionCoord(pos.getY());
        int z = SectionPos.blockToSectionCoord(pos.getZ());
        return TYPES[Math.floorMod(x * 7 + y * 3 + z * 5, TYPES.length)];
    }

    static Holder<PoiType> holder(int id) {
        return BuiltInRegistries.POINT_OF_INTEREST_TYPE.get(id).orElseThrow();
    }

    static Predicate<Holder<PoiType>> is(int id) {
        ResourceKey<PoiType> key = holder(id).unwrapKey().orElseThrow();
        return type -> type.is(key);
    }

    static BlockPos randomPos() {
        int x = script.nextInt(96) - 48;
        int y = script.nextInt(64) - 16;
        int z = script.nextInt(96) - 48;
        return new BlockPos(x, y, z);
    }

    static String show(BlockPos pos) {
        return pos.getX() + "," + pos.getY() + "," + pos.getZ();
    }

    static PoiManager.Occupancy occupancy() {
        return PoiManager.Occupancy.values()[script.nextInt(3)];
    }

    static PoiManager open(Path folder) {
        ChunkIOErrorReporter reporter = new ChunkIOErrorReporter() {
            @Override
            public void reportChunkLoadFailure(Throwable throwable, RegionStorageInfo info, ChunkPos pos) {
                OUT.println("load failure " + pos);
            }

            @Override
            public void reportChunkSaveFailure(Throwable throwable, RegionStorageInfo info, ChunkPos pos) {
                OUT.println("save failure " + pos);
            }
        };
        PoiManager manager = new PoiManager(
            new RegionStorageInfo("world", Level.OVERWORLD, "poi"),
            folder,
            DataFixers.getDataFixer(),
            true,
            RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY),
            bareLevel()
        );
        replace(manager, "errorReporter", reporter);
        replace(manager, "levelHeightAccessor", LevelHeightAccessor.create(-64, 384));
        return manager;
    }

    static ServerLevel bareLevel() {
        try {
            Field field = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe");
            field.setAccessible(true);
            Object unsafe = field.get(null);
            return (ServerLevel) unsafe.getClass().getMethod("allocateInstance", Class.class).invoke(unsafe, ServerLevel.class);
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    static void replace(PoiManager manager, String name, Object value) {
        try {
            Field field = SectionStorage.class.getDeclaredField(name);
            field.setAccessible(true);
            field.set(manager, value);
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    static void step(PoiManager manager, int index) {
        int op = script.nextInt(10);
        if (op < 4 || placed.isEmpty()) {
            BlockPos pos = randomPos();
            int type = typeFor(pos);
            boolean added = manager.add(pos, holder(type)) != null;
            if (added) {
                placed.add(pos);
            }
            OUT.println(index + " add " + show(pos) + " " + type + " " + added);
        } else if (op == 4) {
            BlockPos pos = placed.remove(script.nextInt(placed.size()));
            manager.remove(pos);
            OUT.println(index + " remove " + show(pos));
        } else if (op == 5) {
            int type = TYPES[script.nextInt(TYPES.length)];
            BlockPos center = randomPos();
            int radius = script.nextInt(48);
            Optional<BlockPos> taken = manager.take(is(type), (t, p) -> true, center, radius);
            OUT.println(index + " take " + type + " " + show(center) + " " + radius + " " + taken.map(PoiParity::show).orElse("none"));
        } else if (op == 6) {
            BlockPos pos = placed.get(script.nextInt(placed.size()));
            String released;
            try {
                released = Boolean.toString(manager.release(pos));
            } catch (IllegalStateException missing) {
                released = "missing";
            }
            OUT.println(index + " release " + show(pos) + " " + released);
        } else if (op == 7) {
            int type = TYPES[script.nextInt(TYPES.length)];
            BlockPos center = randomPos();
            int radius = script.nextInt(48);
            PoiManager.Occupancy occupancy = occupancy();
            Optional<BlockPos> closest = manager.findClosest(is(type), center, radius, occupancy);
            OUT.println(index + " closest " + type + " " + show(center) + " " + radius + " " + occupancy + " " + closest.map(PoiParity::show).orElse("none"));
        } else if (op == 8) {
            int type = TYPES[script.nextInt(TYPES.length)];
            BlockPos center = randomPos();
            int radius = script.nextInt(48);
            PoiManager.Occupancy occupancy = occupancy();
            StringBuilder line = new StringBuilder(index + " range " + type + " " + show(center) + " " + radius + " " + occupancy);
            manager.getInRange(is(type), center, radius, occupancy).forEach(record -> line.append(" ").append(show(record.getPos())).append("/").append(record.getFreeTickets()));
            OUT.println(line);
        } else {
            int type = TYPES[script.nextInt(TYPES.length)];
            BlockPos center = randomPos();
            int radius = script.nextInt(48);
            PoiManager.Occupancy occupancy = occupancy();
            Optional<BlockPos> picked = manager.getRandom(is(type), p -> true, occupancy, center, radius, script);
            OUT.println(index + " random " + type + " " + show(center) + " " + radius + " " + occupancy + " " + picked.map(PoiParity::show).orElse("none"));
        }
    }

    public static void main(String[] args) throws Exception {
        try {
            run(args);
        } catch (Throwable error) {
            for (Throwable cause = error; cause != null; cause = cause.getCause()) {
                ERR.println("ERROR " + cause);
                for (StackTraceElement element : cause.getStackTrace()) {
                    ERR.println("  " + element);
                }
            }
            System.exit(1);
        }
    }

    static void save(PoiManager manager) throws Exception {
        manager.flushAll();
        java.lang.reflect.Field storage = net.minecraft.world.level.chunk.storage.SectionStorage.class.getDeclaredField("simpleRegionStorage");
        storage.setAccessible(true);
        ((net.minecraft.world.level.chunk.storage.SimpleRegionStorage) storage.get(manager)).synchronize(true).join();
        manager.close();
    }

    static void run(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        int steps = Integer.parseInt(args[0]);
        for (int arg = 1; arg < args.length; arg += 2) {
            OUT.println("seed " + args[arg]);
            script = RandomSource.create(Long.parseLong(args[arg]));
            placed.clear();
            Path folder = Path.of(args[arg + 1]);
            PoiManager manager = open(folder);
            for (int index = 0; index < steps; index++) {
                step(manager, index);
            }
            save(manager);
            OUT.println("reopen");
            manager = open(folder);
            for (int index = steps; index < steps * 2; index++) {
                step(manager, index);
            }
            save(manager);
        }
    }
}
