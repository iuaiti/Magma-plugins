import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderOwner;
import net.minecraft.core.registries.Registries;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.tags.DamageTypeTags;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.damagesource.DamageSource;
import net.minecraft.world.damagesource.DamageType;
import net.minecraft.world.entity.Entity;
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
import net.minecraft.world.entity.animal.polarbear.PolarBear;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessPolarBear extends PolarBear implements MobShell.Recorded {
    static final DamageSource PANIC = panicSource();
    RandomSource random;
    MobShell.Navigation navigation;
    List<String> events;
    boolean ground;
    boolean water;
    boolean panic;
    int age;
    long angerEnd;
    LivingEntity hurtBy;
    int hurtByTime;

    HarnessPolarBear() {
        super(null, null);
    }

    static DamageSource panicSource() {
        try {
            ResourceKey<DamageType> key = ResourceKey.create(Registries.DAMAGE_TYPE, Identifier.withDefaultNamespace("harness"));
            Holder.Reference<DamageType> holder = Holder.Reference.createStandAlone(new HolderOwner<>() {
            }, key);
            Method bindTags = Holder.Reference.class.getDeclaredMethod("bindTags", java.util.Collection.class);
            bindTags.setAccessible(true);
            bindTags.invoke(holder, Set.of(DamageTypeTags.PANIC_CAUSES, DamageTypeTags.PANIC_ENVIRONMENTAL_CAUSES));
            return new DamageSource(holder);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    static HarnessPolarBear create(MobShell.Shell level, long seed, int id, RandomSource script) {
        HarnessPolarBear mob = MobShell.allocate(HarnessPolarBear.class);
        MobShell.body(mob, level, id);
        MobShell.set(mob, Entity.class, "type", EntityTypes.POLAR_BEAR);
        MobShell.set(mob, Entity.class, "deltaMovement", Vec3.ZERO);
        mob.random = RandomSource.create(seed);
        MobShell.set(mob, Entity.class, "random", mob.random);
        mob.events = new ArrayList<>();
        mob.angerEnd = -1L;
        mob.navigation = MobShell.navigation(level, mob, mob.events);
        mob.navigation.script = script;
        mob.navigation.chases = true;
        mob.clearHome();
        mob.moveTo(0.5, 0.0, 0.5);
        mob.lookControl = new StandardLookControl(mob);
        mob.moveControl = new MoveControl<>(mob);
        mob.jumpControl = new JumpControl(mob);
        MobShell.set(mob, Mob.class, "navigation", mob.navigation);
        MobShell.set(mob, Mob.class, "goalSelector", new GoalSelector());
        MobShell.set(mob, Mob.class, "targetSelector", new GoalSelector());
        mob.registerGoals();
        level.entities.add(mob);
        return mob;
    }

    @Override
    public List<String> events() {
        return this.events;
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
        MobShell.place(this, x, y, z, 0.9F, 0.9F);
    }

    @Override
    public RandomSource getRandom() {
        return this.random;
    }

    @Override
    public double getAttributeValue(Holder<Attribute> attribute) {
        return attribute == Attributes.FOLLOW_RANGE ? 20.0 : 0.25;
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
        return this.water;
    }

    @Override
    public boolean isInWater() {
        return this.water;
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
    public double getFluidHeight(TagKey<Fluid> fluid) {
        return 0.0;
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
    public boolean isPassenger() {
        return false;
    }

    @Override
    public boolean isPanicking() {
        return false;
    }

    @Override
    public int getAge() {
        return this.age;
    }

    @Override
    public ItemStack getMainHandItem() {
        return ItemStack.EMPTY;
    }

    @Override
    public boolean isUsingItem() {
        return false;
    }

    @Override
    public PlayerTeam getTeam() {
        return null;
    }

    @Override
    public DamageSource getLastDamageSource() {
        return this.panic ? PANIC : null;
    }

    @Override
    public long getPersistentAngerEndTime() {
        return this.angerEnd;
    }

    @Override
    public void setPersistentAngerEndTime(long endTime) {
        this.angerEnd = endTime;
        this.events.add("angerEnd " + endTime);
    }

    @Override
    public void setStanding(boolean value) {
        this.events.add("standing " + value);
    }

    @Override
    protected void playWarningSound() {
        this.events.add("warn");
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
    public void setLastHurtByMob(LivingEntity hurtBy) {
        this.hurtBy = hurtBy;
        this.hurtByTime = this.tickCount;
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
