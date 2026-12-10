import java.lang.reflect.Constructor;
import java.util.ArrayList;
import java.util.EnumMap;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.tags.FluidTags;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.MoverType;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.SmoothSwimmingLookControl;
import net.minecraft.world.entity.ai.control.SmoothSwimmingMoveControl;
import net.minecraft.world.entity.ai.goal.BreathAirGoal;
import net.minecraft.world.entity.ai.goal.DolphinJumpGoal;
import net.minecraft.world.entity.ai.goal.FollowPlayerRiddenEntityGoal;
import net.minecraft.world.entity.ai.goal.target.HurtByTargetGoal;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.monster.Enemy;
import net.minecraft.world.entity.ai.goal.Goal;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.goal.LookAtPlayerGoal;
import net.minecraft.world.entity.ai.goal.RandomLookAroundGoal;
import net.minecraft.world.entity.ai.goal.RandomSwimmingGoal;
import net.minecraft.world.entity.ai.goal.TryFindLiquidGoal;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.animal.dolphin.Dolphin;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.pathfinder.PathType;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.scores.PlayerTeam;
import java.util.Optional;

final class HarnessDolphin extends Dolphin implements MobShell.Recorded {
    RandomSource random;
    HarnessCod.Swimming navigation;
    List<String> events;
    boolean ground;
    boolean water;
    boolean eyeWater;

    HarnessDolphin() {
        super(null, null);
    }

    static HarnessDolphin create(MobShell.Shell level, long seed, int id, RandomSource script) {
        HarnessDolphin mob = MobShell.allocate(HarnessDolphin.class);
        MobShell.set(mob, Entity.class, "level", level);
        MobShell.set(mob, Entity.class, "id", id);
        MobShell.set(mob, Entity.class, "type", EntityTypes.DOLPHIN);
        MobShell.set(mob, Entity.class, "dimensions", EntityDimensions.scalable(0.9F, 0.6F));
        MobShell.set(mob, Entity.class, "eyeHeight", 0.3F);
        MobShell.set(mob, Entity.class, "deltaMovement", Vec3.ZERO);
        MobShell.set(mob, Mob.class, "pathfindingMalus", new EnumMap<>(PathType.class));
        MobShell.set(mob, Mob.class, "sensing", new net.minecraft.world.entity.ai.sensing.Sensing(mob));
        SynchedEntityData.Builder data = new SynchedEntityData.Builder(mob);
        mob.defineSynchedData(data);
        MobShell.set(mob, Entity.class, "entityData", data.build());
        mob.random = RandomSource.create(seed);
        MobShell.set(mob, Entity.class, "random", mob.random);
        mob.events = new ArrayList<>();
        HarnessCod.Swimming navigation = MobShell.allocate(HarnessCod.Swimming.class);
        MobShell.set(navigation, PathNavigation.class, "level", level);
        navigation.mover = mob;
        navigation.events = mob.events;
        navigation.script = script;
        mob.navigation = navigation;
        mob.clearHome();
        mob.moveTo(0.5, 5.0, 0.5);
        mob.moveControl = new SmoothSwimmingMoveControl<>(mob, 85, 10, 0.02F, 0.1F, true);
        mob.lookControl = new SmoothSwimmingLookControl(mob, 10);
        mob.jumpControl = new JumpControl(mob);
        MobShell.set(mob, Mob.class, "navigation", mob.navigation);
        MobShell.set(mob, Mob.class, "goalSelector", new GoalSelector());
        MobShell.set(mob, Mob.class, "targetSelector", new GoalSelector());
        level.entities.add(mob);
        return mob;
    }

    void install() {
        this.goalSelector.addGoal(0, new BreathAirGoal(this));
        this.goalSelector.addGoal(0, new TryFindLiquidGoal(this, FluidTags.DOLPHIN_TRIES_TO_FIND));
        this.goalSelector.addGoal(2, this.swimWithPlayer());
        this.goalSelector.addGoal(4, new RandomSwimmingGoal(this, 1.0, 10));
        this.goalSelector.addGoal(4, new RandomLookAroundGoal(this));
        this.goalSelector.addGoal(5, new LookAtPlayerGoal(this, Player.class, 6.0F));
        this.goalSelector.addGoal(5, new DolphinJumpGoal(this, 10));
        this.goalSelector.addGoal(8, new FollowPlayerRiddenEntityGoal(this, HarnessPig.class));
        this.targetSelector.addGoal(1, new HurtByTargetGoal(this, Enemy.class).setAlertOthers());
    }

    Goal swimWithPlayer() {
        try {
            Class<?> type = Class.forName("net.minecraft.world.entity.animal.dolphin.Dolphin$DolphinSwimWithPlayerGoal");
            Constructor<?> constructor = type.getDeclaredConstructor(Dolphin.class, double.class);
            constructor.setAccessible(true);
            return (Goal) constructor.newInstance(this, 4.0);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    LivingEntity hurtBy;
    int hurtByTime;

    @Override
    public List<String> events() {
        return this.events;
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

    GoalSelector goals() {
        return this.goalSelector;
    }

    GoalSelector targets() {
        return this.targetSelector;
    }

    boolean jumpingNow() {
        return this.jumping;
    }

    int idle() {
        return this.noActionTime;
    }

    void think() {
        this.serverAiStep();
    }

    void moveTo(double x, double y, double z) {
        MobShell.place(this, x, y, z, 0.9F, 0.6F);
    }

    @Override
    public void move(MoverType type, Vec3 delta) {
        this.events.add("move " + MobShell.bits(delta.x) + " " + MobShell.bits(delta.y) + " " + MobShell.bits(delta.z));
    }

    @Override
    public RandomSource getRandom() {
        return this.random;
    }

    @Override
    public double getAttributeValue(Holder<Attribute> attribute) {
        return attribute == Attributes.FOLLOW_RANGE ? 16.0 : 1.2F;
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
    public void setLastHurtByMob(LivingEntity hurtBy) {
        this.hurtBy = hurtBy;
        this.hurtByTime = this.tickCount;
    }

    @Override
    public float getPathfindingMalus(PathType type) {
        return type == PathType.BLOCKED ? -1.0F : 0.0F;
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
    public boolean isInWater() {
        return this.water;
    }

    @Override
    public boolean isInLiquid() {
        return this.isInWater() || this.isInLava();
    }

    @Override
    public boolean isEyeInFluid(TagKey<Fluid> fluid) {
        return this.eyeWater;
    }

    @Override
    public boolean isInLava() {
        return false;
    }

    @Override
    public boolean isOnFire() {
        return false;
    }

    @Override
    public boolean isAlive() {
        return true;
    }

    @Override
    public PlayerTeam getTeam() {
        return null;
    }

    @Override
    public double getVisibilityPercent(ServerLevel level, Entity targeting) {
        return 1.0;
    }

    @Override
    public boolean hasLineOfSight(Entity target) {
        return Math.floorMod(target.getId() * 7 + (int) Math.floor(target.getX()), 3) != 0;
    }

    @Override
    public float getWalkTargetValue(BlockPos pos, net.minecraft.world.level.LevelReader level) {
        return Math.floorMod(pos.getX() * 7 + pos.getZ() * 13 + pos.getY() * 3, 11);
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
}
