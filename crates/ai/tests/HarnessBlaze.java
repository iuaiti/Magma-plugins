import java.util.ArrayList;
import java.util.EnumMap;
import java.util.List;
import java.util.Optional;
import net.minecraft.network.syncher.EntityDataAccessor;
import net.minecraft.world.entity.Pose;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.StandardLookControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.ai.sensing.Sensing;
import net.minecraft.world.entity.monster.Blaze;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.pathfinder.PathType;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessBlaze extends Blaze implements MobShell.Recorded {
    RandomSource random;
    MobShell.Navigation navigation;
    List<String> events;
    boolean ground;
    LivingEntity hurtBy;
    int hurtByTime;

    HarnessBlaze() {
        super(null, null);
    }

    static HarnessBlaze create(MobShell.Shell level, long seed, int id, RandomSource script) {
        HarnessBlaze mob = MobShell.allocate(HarnessBlaze.class);
        MobShell.set(mob, Entity.class, "level", level);
        MobShell.set(mob, Entity.class, "id", id);
        MobShell.set(mob, Entity.class, "type", EntityTypes.BLAZE);
        MobShell.set(mob, Entity.class, "dimensions", EntityDimensions.scalable(0.6F, 1.8F));
        MobShell.set(mob, Entity.class, "eyeHeight", 1.53F);
        MobShell.set(mob, Entity.class, "deltaMovement", Vec3.ZERO);
        MobShell.set(mob, Mob.class, "pathfindingMalus", new EnumMap<>(PathType.class));
        MobShell.set(mob, Mob.class, "sensing", new Sensing(mob));
        MobShell.set(mob, Blaze.class, "allowedHeightOffset", 0.5F);
        SynchedEntityData.Builder data = new SynchedEntityData.Builder(mob);
        mob.defineSynchedData(data);
        MobShell.set(mob, Entity.class, "entityData", data.build());
        mob.random = RandomSource.create(seed);
        MobShell.set(mob, Entity.class, "random", mob.random);
        mob.events = new ArrayList<>();
        mob.navigation = MobShell.navigation(level, mob, mob.events);
        mob.navigation.script = script;
        mob.clearHome();
        mob.moveTo(0.5, 0.0, 0.5);
        mob.lookControl = new StandardLookControl(mob);
        mob.moveControl = new MoveControl<>(mob);
        mob.jumpControl = new JumpControl(mob);
        MobShell.set(mob, Mob.class, "navigation", mob.navigation);
        MobShell.set(mob, Mob.class, "goalSelector", new GoalSelector());
        MobShell.set(mob, Mob.class, "targetSelector", new GoalSelector());
        level.entities.add(mob);
        mob.registerGoals();
        return mob;
    }

    @Override
    public List<String> events() {
        return this.events;
    }

    @SuppressWarnings({"unchecked", "rawtypes"})
    static void define(SynchedEntityData.Builder data, String name, Object value) {
        try {
            java.lang.reflect.Field field = Entity.class.getDeclaredField(name);
            field.setAccessible(true);
            data.define((EntityDataAccessor) field.get(null), value);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    @Override
    protected void defineSynchedData(SynchedEntityData.Builder entityData) {
        define(entityData, "DATA_SHARED_FLAGS_ID", (byte) 0);
        define(entityData, "DATA_AIR_SUPPLY_ID", 300);
        define(entityData, "DATA_CUSTOM_NAME_VISIBLE", false);
        define(entityData, "DATA_CUSTOM_NAME", Optional.empty());
        define(entityData, "DATA_SILENT", false);
        define(entityData, "DATA_NO_GRAVITY", false);
        define(entityData, "DATA_POSE", Pose.STANDING);
        define(entityData, "DATA_TICKS_FROZEN", 0);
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
        MobShell.place(this, x, y, z, 0.6F, 1.8F);
    }

    @Override
    public RandomSource getRandom() {
        return this.random;
    }

    @Override
    public double getAttributeValue(Holder<Attribute> attribute) {
        return attribute == Attributes.FOLLOW_RANGE ? 48.0 : 0.23;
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
        return false;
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
    public boolean doHurtTarget(ServerLevel level, Entity target) {
        this.events.add("hurt " + target.getId());
        return true;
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
}
