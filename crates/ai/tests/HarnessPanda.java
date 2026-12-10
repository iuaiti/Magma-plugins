import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.Set;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderOwner;
import net.minecraft.core.registries.Registries;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.tags.DamageTypeTags;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.damagesource.DamageSource;
import net.minecraft.world.damagesource.DamageType;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.StandardLookControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.goal.LookAtPlayerGoal;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.animal.Animal;
import net.minecraft.world.entity.animal.panda.Panda;
import net.minecraft.world.entity.item.ItemEntity;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessPanda extends Panda implements MobShell.Recorded {
    static final float SIZE = 0.9F;
    static final DamageSource PANIC = panicSource();
    RandomSource random;
    MobShell.Navigation navigation;
    List<String> events;
    boolean alive;
    boolean panic;
    boolean floating;
    boolean inLove;
    int age;
    ItemStack mouth;
    LivingEntity hurtBy;
    int hurtByTime;

    HarnessPanda() {
        super(null, null);
    }

    static final class Morsel extends ItemEntity {
        ItemStack stack;

        Morsel() {
            super(null, null);
        }

        @Override
        public ItemStack getItem() {
            return this.stack;
        }
    }

    static DamageSource panicSource() {
        try {
            ResourceKey<DamageType> key = ResourceKey.create(Registries.DAMAGE_TYPE, Identifier.withDefaultNamespace("harness_environment"));
            Holder.Reference<DamageType> holder = Holder.Reference.createStandAlone(new HolderOwner<>() {
            }, key);
            Method bindTags = Holder.Reference.class.getDeclaredMethod("bindTags", java.util.Collection.class);
            bindTags.setAccessible(true);
            bindTags.invoke(holder, Set.of(DamageTypeTags.PANIC_ENVIRONMENTAL_CAUSES));
            return new DamageSource(holder);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    static HarnessPanda create(MobShell.Shell level, long seed, int id, RandomSource script) {
        HarnessPanda mob = MobShell.allocate(HarnessPanda.class);
        MobShell.body(mob, level, id);
        MobShell.set(mob, Entity.class, "type", EntityTypes.PANDA);
        MobShell.set(mob, Entity.class, "deltaMovement", Vec3.ZERO);
        SynchedEntityData.Builder data = new SynchedEntityData.Builder(mob);
        mob.defineSynchedData(data);
        MobShell.set(mob, Entity.class, "entityData", data.build());
        mob.random = RandomSource.create(seed);
        MobShell.set(mob, Entity.class, "random", mob.random);
        mob.alive = true;
        mob.mouth = ItemStack.EMPTY;
        mob.events = new ArrayList<>();
        mob.navigation = MobShell.navigation(level, mob, mob.events);
        mob.navigation.script = script;
        mob.navigation.chases = true;
        mob.clearHome();
        mob.moveTo(0.5, 0.0, 0.5);
        level.entities.add(mob);
        return mob;
    }

    void install() {
        try {
            Constructor<?> move = Class.forName("net.minecraft.world.entity.animal.panda.Panda$PandaMoveControl").getDeclaredConstructor(Panda.class);
            move.setAccessible(true);
            this.moveControl = (MoveControl<?>) move.newInstance(this);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
        this.lookControl = new StandardLookControl(this);
        this.jumpControl = new JumpControl(this);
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

    Object field(String name) {
        try {
            Field field = Panda.class.getDeclaredField(name);
            field.setAccessible(true);
            return field.get(this);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    int flags() {
        return (this.isSneezing() ? 2 : 0) | (this.isRolling() ? 4 : 0) | (this.isSitting() ? 8 : 0) | (this.isOnBack() ? 16 : 0);
    }

    int lookAt() {
        try {
            Field field = LookAtPlayerGoal.class.getDeclaredField("lookAt");
            field.setAccessible(true);
            Entity seen = (Entity) field.get(this.field("lookAtPlayerGoal"));
            return seen == null ? -1 : seen.getId();
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    void gotBamboo() {
        MobShell.set(this, Panda.class, "gotBamboo", true);
    }

    void after() {
        if (this.isWorried()) {
            if (this.level().isThundering()) {
                this.sit(true);
                this.eat(false);
            } else if (!this.isEating()) {
                this.sit(false);
            }
        }
        if (this.getTarget() == null) {
            MobShell.set(this, Panda.class, "gotBamboo", false);
            MobShell.set(this, Panda.class, "didBite", false);
        }
        if (this.getUnhappyCounter() > 0) {
            this.setUnhappyCounter(this.getUnhappyCounter() - 1);
        }
        if (this.isSneezing()) {
            this.setSneezeCounter(this.getSneezeCounter() + 1);
            if (this.getSneezeCounter() > 20) {
                this.sneeze(false);
            }
        }
        if (this.isRolling()) {
            this.rollCounter++;
            if (this.rollCounter > 32) {
                this.roll(false);
            }
        } else {
            this.rollCounter = 0;
        }
        if (this.isSitting()) {
            this.setXRot(0.0F);
        }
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
        MobShell.place(this, x, y, z, SIZE, SIZE);
    }

    @Override
    public RandomSource getRandom() {
        return this.random;
    }

    @Override
    public double getAttributeValue(Holder<Attribute> attribute) {
        if (attribute == Attributes.FOLLOW_RANGE) {
            return 16.0;
        }
        return attribute == Attributes.TEMPT_RANGE ? 10.0 : 0.15;
    }

    @Override
    public float maxUpStep() {
        return 0.6F;
    }

    @Override
    public boolean onGround() {
        return true;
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
        return this.floating;
    }

    @Override
    public boolean isOnFire() {
        return false;
    }

    @Override
    public boolean isAlive() {
        return this.alive;
    }

    @Override
    public boolean isInLove() {
        return this.inLove;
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
    public boolean isSilent() {
        return false;
    }

    @Override
    public DamageSource getLastDamageSource() {
        return this.panic ? PANIC : null;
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
    public float getWalkTargetValue(BlockPos pos, LevelReader level) {
        return Math.floorMod(pos.getX() * 7 + pos.getZ() * 13 + pos.getY() * 3, 11);
    }

    @Override
    public void spawnChildFromBreeding(ServerLevel level, Animal partner) {
        this.events.add("breed " + partner.getId());
    }

    @Override
    public boolean isWithinMeleeAttackRange(LivingEntity target) {
        double dx = target.getX() - this.getX();
        double dz = target.getZ() - this.getZ();
        return dx * dx + dz * dz < 4.0;
    }

    @Override
    public boolean doHurtTarget(ServerLevel level, Entity target) {
        if (!this.isAggressive()) {
            MobShell.set(this, Panda.class, "didBite", true);
        }
        this.events.add("hurt " + target.getId());
        return true;
    }

    @Override
    public void playSound(SoundEvent sound, float volume, float pitch) {
        this.events.add("sound " + sound.location().getPath());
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
    public ItemStack getMainHandItem() {
        return this.mouth;
    }

    @Override
    public ItemStack getItemBySlot(EquipmentSlot slot) {
        return slot == EquipmentSlot.MAINHAND ? this.mouth : ItemStack.EMPTY;
    }

    @Override
    public void setItemSlot(EquipmentSlot slot, ItemStack stack) {
        this.mouth = stack;
    }

    @Override
    public ItemEntity spawnAtLocation(ServerLevel level, ItemStack stack) {
        this.events.add("drop");
        return null;
    }

    @Override
    public boolean isUsingItem() {
        return false;
    }

    @Override
    public boolean isPassenger() {
        return false;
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
