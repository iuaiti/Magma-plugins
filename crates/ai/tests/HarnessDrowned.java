import java.lang.reflect.Constructor;
import java.util.ArrayList;
import java.util.EnumMap;
import java.util.List;
import java.util.Optional;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityEquipment;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.StandardLookControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.navigation.AmphibiousPathNavigation;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.ai.sensing.Sensing;
import net.minecraft.world.entity.monster.zombie.Drowned;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.pathfinder.Node;
import net.minecraft.world.level.pathfinder.Path;
import net.minecraft.world.level.pathfinder.PathType;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessDrowned extends Drowned implements MobShell.Recorded {
    static final float WIDTH = 0.6F;
    static final float HEIGHT = 1.95F;
    RandomSource random;
    Tide navigation;
    List<String> events;
    LivingEntity hurtBy;
    int hurtByTime;
    ItemStack mainHand;
    boolean using;
    boolean ground;
    boolean wet;

    HarnessDrowned() {
        super(null, null);
    }

    static HarnessDrowned create(MobShell.Shell level, long seed, int id) {
        HarnessDrowned mob = MobShell.allocate(HarnessDrowned.class);
        MobShell.set(mob, Entity.class, "level", level);
        MobShell.set(mob, Entity.class, "id", id);
        MobShell.set(mob, Entity.class, "type", EntityTypes.DROWNED);
        MobShell.set(mob, Entity.class, "dimensions", EntityDimensions.scalable(WIDTH, HEIGHT));
        MobShell.set(mob, Entity.class, "eyeHeight", 1.74F);
        MobShell.set(mob, Entity.class, "deltaMovement", Vec3.ZERO);
        MobShell.set(mob, LivingEntity.class, "equipment", new EntityEquipment());
        MobShell.set(mob, Mob.class, "pathfindingMalus", new EnumMap<>(PathType.class));
        MobShell.set(mob, Mob.class, "sensing", new Sensing(mob));
        SynchedEntityData.Builder data = new SynchedEntityData.Builder(mob);
        mob.defineSynchedData(data);
        MobShell.set(mob, Entity.class, "entityData", data.build());
        mob.random = RandomSource.create(seed);
        mob.events = new ArrayList<>();
        mob.mainHand = ItemStack.EMPTY;
        mob.clearHome();
        mob.moveTo(0.5, 0.0, 0.5);
        level.entities.add(mob);
        return mob;
    }

    void install(MobShell.Shell level, RandomSource script) {
        this.navigation = MobShell.allocate(Tide.class);
        MobShell.set(this.navigation, PathNavigation.class, "level", level);
        this.navigation.mob = this;
        this.navigation.events = this.events;
        this.navigation.script = script;
        this.navigation.target = Vec3.ZERO;
        try {
            Constructor<?> move = Class.forName("net.minecraft.world.entity.monster.zombie.Drowned$DrownedMoveControl").getDeclaredConstructor(Drowned.class);
            move.setAccessible(true);
            this.moveControl = (MoveControl<?>) move.newInstance(this);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
        this.lookControl = new StandardLookControl(this);
        this.jumpControl = new JumpControl(this);
        this.setPathfindingMalus(PathType.WATER, 0.0F);
        MobShell.set(this, Mob.class, "navigation", this.navigation);
        MobShell.set(this, Mob.class, "goalSelector", new GoalSelector());
        MobShell.set(this, Mob.class, "targetSelector", new GoalSelector());
        this.registerGoals();
    }

    @Override
    protected void defineSynchedData(SynchedEntityData.Builder entityData) {
        HarnessBlaze.define(entityData, "DATA_SHARED_FLAGS_ID", (byte) 0);
        HarnessBlaze.define(entityData, "DATA_AIR_SUPPLY_ID", 300);
        HarnessBlaze.define(entityData, "DATA_CUSTOM_NAME_VISIBLE", false);
        HarnessBlaze.define(entityData, "DATA_CUSTOM_NAME", Optional.empty());
        HarnessBlaze.define(entityData, "DATA_SILENT", false);
        HarnessBlaze.define(entityData, "DATA_NO_GRAVITY", false);
        HarnessBlaze.define(entityData, "DATA_POSE", Pose.STANDING);
        HarnessBlaze.define(entityData, "DATA_TICKS_FROZEN", 0);
        super.defineSynchedData(entityData);
    }

    @Override
    public List<String> events() {
        return this.events;
    }

    MoveControl<?> move() {
        return this.moveControl;
    }

    GoalSelector goals() {
        return this.goalSelector;
    }

    GoalSelector targets() {
        return this.targetSelector;
    }

    boolean jumpingNow() {
        return this.jumping;
    }

    void rouse() {
        this.noActionTime = 0;
    }

    int idle() {
        return this.noActionTime;
    }

    void think() {
        this.serverAiStep();
    }

    void moveTo(double x, double y, double z) {
        MobShell.place(this, x, y, z, WIDTH, HEIGHT);
    }

    @Override
    public RandomSource getRandom() {
        return this.random;
    }

    @Override
    public double getAttributeValue(Holder<Attribute> attribute) {
        return attribute == Attributes.FOLLOW_RANGE ? 35.0 : 0.23;
    }

    @Override
    public float maxUpStep() {
        return 0.6F;
    }

    @Override
    public boolean onGround() {
        return this.ground;
    }

    @Override
    public boolean isInLiquid() {
        return false;
    }

    @Override
    public boolean isInWater() {
        return this.wet;
    }

    @Override
    public boolean isInLava() {
        return false;
    }

    @Override
    public boolean isFluidDeepEnoughToSwim(TagKey<Fluid> fluid) {
        return false;
    }

    @Override
    public boolean isAlive() {
        return true;
    }

    @Override
    public boolean isBaby() {
        return false;
    }

    @Override
    public ItemStack getMainHandItem() {
        return this.mainHand;
    }

    @Override
    public boolean isUsingItem() {
        return this.using;
    }

    @Override
    public void startUsingItem(InteractionHand hand) {
        if (this.using) {
            return;
        }
        this.events.add("startUsing " + hand.name());
        this.using = true;
    }

    @Override
    public void stopUsingItem() {
        this.events.add("stopUsing");
        this.using = false;
    }

    @Override
    public void performRangedAttack(LivingEntity target, float power) {
        this.events.add("shoot " + target.getId() + " " + Float.floatToRawIntBits(power));
    }

    @Override
    public boolean isPassenger() {
        return false;
    }

    @Override
    public Entity getRootVehicle() {
        return this;
    }

    @Override
    public PlayerTeam getTeam() {
        return null;
    }

    @Override
    public boolean hasLineOfSight(Entity target) {
        return Math.floorMod(target.getId() * 7 + (int) Math.floor(target.getX()), 3) != 0;
    }

    @Override
    public float getWalkTargetValue(BlockPos pos, LevelReader level) {
        return Math.floorMod(pos.getX() * 7 + pos.getZ() * 13 + pos.getY() * 3, 11);
    }

    @Override
    public boolean isWithinMeleeAttackRange(LivingEntity target) {
        double dx = target.getX() - this.getX();
        double dz = target.getZ() - this.getZ();
        return dx * dx + dz * dz < 4.0;
    }

    @Override
    public boolean doHurtTarget(ServerLevel level, Entity target) {
        this.events.add("hurt " + target.getId());
        return true;
    }

    @Override
    public void swingForAttack(InteractionHand hand) {
        this.events.add("swing");
    }

    @Override
    public boolean isSwinging() {
        return false;
    }

    @Override
    public InteractionHand getUsedItemHand() {
        return InteractionHand.MAIN_HAND;
    }

    @Override
    public void setAggressive(boolean aggressive) {
        this.events.add("aggressive " + aggressive);
    }

    @Override
    public LivingEntity getLastHurtByMob() {
        return this.hurtBy;
    }

    @Override
    public int getLastHurtByMobTimestamp() {
        return this.hurtByTime;
    }

    @Override
    public LivingEntity getControllingPassenger() {
        return null;
    }

    @Override
    public Entity getFirstPassenger() {
        return null;
    }

    @Override
    public PathNavigation getNavigation() {
        return this.navigation;
    }

    static final class Tide extends AmphibiousPathNavigation {
        Mob mob;
        List<String> events;
        RandomSource script;
        boolean navigating;
        Vec3 target;
        double speed;

        Tide() {
            super(null, null);
        }

        @Override
        public boolean isDone() {
            return !this.navigating;
        }

        @Override
        public void stop() {
            this.navigating = false;
            this.events.add("stop");
        }

        @Override
        public void setCanFloat(boolean canFloat) {
        }

        @Override
        public Path getPath() {
            return this.navigating ? new Path(List.of(new Node(0, 0, 0)), BlockPos.containing(this.target), true) : null;
        }

        @Override
        public Path createPath(Entity entity, int reach) {
            boolean found = this.script.nextInt(4) != 0;
            this.events.add("createPath " + entity.getId() + " " + reach + " " + found);
            this.target = entity.position();
            return found ? new Path(List.of(new Node(0, 0, 0)), entity.blockPosition(), true) : null;
        }

        @Override
        public boolean moveTo(Path path, double speed) {
            this.navigating = path != null;
            this.speed = speed;
            this.events.add("follow " + (path != null) + " " + MobShell.bits(speed));
            return path != null;
        }

        boolean follow(Vec3 target, double speed) {
            boolean found = this.script.nextInt(5) != 0;
            this.navigating = found;
            this.target = target;
            this.speed = speed;
            return found;
        }

        @Override
        public boolean moveTo(Entity entity, double speed) {
            boolean found = this.follow(entity.position(), speed);
            this.events.add("moveToEntity " + entity.getId() + " " + MobShell.bits(speed) + " " + found);
            return found;
        }

        @Override
        public boolean moveTo(Entity entity, int reach, double speed) {
            boolean found = this.follow(entity.position(), speed);
            this.events.add("moveToEntity " + entity.getId() + " " + reach + " " + MobShell.bits(speed) + " " + found);
            return found;
        }

        @Override
        public boolean moveTo(double x, double y, double z, double speed) {
            boolean found = this.follow(new Vec3(x, y, z), speed);
            this.events.add("moveTo " + MobShell.bits(x) + " " + MobShell.bits(y) + " " + MobShell.bits(z) + " " + MobShell.bits(speed) + " " + found);
            return found;
        }

        @Override
        public void tick() {
            if (!this.navigating) {
                return;
            }
            if (this.script.nextInt(10) == 0) {
                this.navigating = false;
            } else {
                this.mob.getMoveControl().setWantedPosition(this.target.x, this.target.y, this.target.z, this.speed);
            }
        }
    }
}
