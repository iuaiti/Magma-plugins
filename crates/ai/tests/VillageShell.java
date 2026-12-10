import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.Collection;
import java.util.Comparator;
import java.util.List;
import java.util.Optional;
import java.util.Set;
import java.util.function.Predicate;
import java.util.stream.Stream;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.SectionPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.ResourceKey;
import net.minecraft.tags.EntityTypeTags;
import net.minecraft.tags.PoiTypeTags;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.ai.village.poi.PoiManager;
import net.minecraft.world.entity.ai.village.poi.PoiRecord;
import net.minecraft.world.entity.ai.village.poi.PoiType;
import net.minecraft.world.entity.ai.village.poi.PoiTypeIds;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.pathfinder.Node;
import net.minecraft.world.level.pathfinder.Path;
import net.minecraft.world.phys.Vec3;

final class VillageShell {
    static final int NOT_VILLAGE = 6;
    static final List<ResourceKey<PoiType>> KINDS = List.of(PoiTypeIds.HOME, PoiTypeIds.MEETING, PoiTypeIds.BEE_NEST, PoiTypeIds.FARMER, PoiTypeIds.ARMORER);

    static Holder.Reference<PoiType> kind(int index) {
        return BuiltInRegistries.POINT_OF_INTEREST_TYPE.getOrThrow(KINDS.get(index));
    }

    static void bind(Holder.Reference<?> holder, Collection<?> tags) {
        try {
            Method bindTags = Holder.Reference.class.getDeclaredMethod("bindTags", Collection.class);
            bindTags.setAccessible(true);
            bindTags.invoke(holder, tags);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    static void bindTags() {
        bind(kind(0), Set.of(PoiTypeTags.VILLAGE));
        bind(kind(1), Set.of(PoiTypeTags.VILLAGE));
        bind(kind(2), Set.of());
        bind(kind(3), Set.of(PoiTypeTags.VILLAGE, PoiTypeTags.ACQUIRABLE_JOB_SITE));
        bind(kind(4), Set.of(PoiTypeTags.VILLAGE, PoiTypeTags.ACQUIRABLE_JOB_SITE));
        bind(EntityTypes.VILLAGER.builtInRegistryHolder(), Set.of(EntityTypeTags.CANDIDATE_FOR_IRON_GOLEM_GIFT));
    }

    static final class Pois extends PoiManager {
        List<PoiRecord> records;
        List<SectionPos> centers;

        Pois() {
            super(null, null, null, false, null, null);
        }

        static Pois create() {
            Pois pois = MobShell.allocate(Pois.class);
            pois.records = new ArrayList<>();
            pois.centers = new ArrayList<>();
            return pois;
        }

        void add(BlockPos pos, int kind, boolean occupied) {
            Holder<PoiType> type = kind(kind);
            int free = occupied ? 0 : type.value().maxTickets();
            this.records.add(new PoiRecord.Packed(pos, type, free).unpack(() -> {}));
        }

        @Override
        public Stream<PoiRecord> getInChunk(Predicate<Holder<PoiType>> predicate, ChunkPos chunkPos, PoiManager.Occupancy occupancy) {
            return this.records
                .stream()
                .filter(record -> SectionPos.blockToSectionCoord(record.getPos().getX()) == chunkPos.x()
                    && SectionPos.blockToSectionCoord(record.getPos().getZ()) == chunkPos.z())
                .sorted(Comparator.comparingInt(record -> SectionPos.blockToSectionCoord(record.getPos().getY())))
                .filter(record -> predicate.test(record.getPoiType()))
                .filter(occupancy.getTest());
        }

        @Override
        public Optional<Holder<PoiType>> getType(BlockPos pos) {
            return this.records.stream().filter(record -> record.getPos().equals(pos)).map(PoiRecord::getPoiType).findFirst();
        }

        @Override
        public boolean exists(BlockPos pos, Predicate<Holder<PoiType>> predicate) {
            return this.getType(pos).filter(predicate).isPresent();
        }

        @Override
        public boolean release(BlockPos pos) {
            PoiRecord record = this.records.stream().filter(found -> found.getPos().equals(pos)).findFirst().orElseThrow();
            try {
                Method release = PoiRecord.class.getDeclaredMethod("releaseTicket");
                release.setAccessible(true);
                return (boolean) release.invoke(record);
            } catch (ReflectiveOperationException error) {
                throw new IllegalStateException(error);
            }
        }

        @Override
        public int sectionsToVillage(SectionPos sectionPos) {
            int best = NOT_VILLAGE;
            for (SectionPos center : this.centers) {
                int distance = Math.max(Math.abs(center.x() - sectionPos.x()), Math.max(Math.abs(center.y() - sectionPos.y()), Math.abs(center.z() - sectionPos.z())));
                best = Math.min(best, distance);
            }
            return best;
        }
    }

    static final class Navigation extends MobShell.Navigation {
        BlockPos targetBlock;

        Navigation() {
        }

        static Navigation create(MobShell.Shell level, Mob mob, List<String> events, RandomSource script) {
            Navigation navigation = MobShell.allocate(Navigation.class);
            MobShell.set(navigation, PathNavigation.class, "level", level);
            navigation.mover = mob;
            navigation.events = events;
            navigation.script = script;
            return navigation;
        }

        @Override
        public void setCanOpenDoors(boolean canOpenDoors) {
            this.events.add("doors " + canOpenDoors);
        }

        @Override
        public BlockPos getTargetPos() {
            return this.targetBlock;
        }

        @Override
        public boolean moveTo(double x, double y, double z, double speed) {
            boolean found = super.moveTo(x, y, z, speed);
            if (found) {
                this.targetBlock = BlockPos.containing(x, y, z);
            }
            return found;
        }

        @Override
        public Path createPath(BlockPos target, int accuracy) {
            boolean found = this.script.nextInt(5) != 0;
            this.events.add("createPath " + target.getX() + " " + target.getY() + " " + target.getZ() + " " + accuracy + " " + found);
            if (!found) {
                return null;
            }
            this.pathTarget = Vec3.atBottomCenterOf(target);
            this.targetBlock = target;
            BlockPos from = this.mover.blockPosition();
            BlockPos middle = new BlockPos((from.getX() + target.getX()) >> 1, target.getY(), (from.getZ() + target.getZ()) >> 1);
            List<Node> nodes = List.of(new Node(from.getX(), from.getY(), from.getZ()), new Node(middle.getX(), middle.getY(), middle.getZ()), new Node(target.getX(), target.getY(), target.getZ()));
            return new Path(nodes, target, true);
        }

        @Override
        public Path getPath() {
            return this.navigating ? this.current : null;
        }
    }
}
