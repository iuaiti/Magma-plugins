import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.UUID;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.network.syncher.EntityDataAccessor;
import net.minecraft.network.syncher.SynchedEntityData;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.damagesource.DamageSource;
import net.minecraft.world.entity.AgeableMob;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityReference;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.animal.chicken.Chicken;
import net.minecraft.world.entity.animal.fox.Fox;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.pathfinder.PathType;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessFox extends Fox implements MobShell.Recorded {
    static final float SIZE = 0.9F;
    static final float EYE = 0.765F;
    static final float WALK_SHIFT = 3.0F;
    static final int SLEEPING = 32;
    static final BlockPos NOWHERE = new BlockPos(0, Integer.MIN_VALUE, 0);
    RandomSource random;
    Trail navigation;
    List<String> events;
    boolean ground;
    boolean alive;
    boolean panic;
    boolean floating;
    boolean inLove;
    int age;
    ItemStack mouth;
    LivingEntity hurtBy;
    int hurtByTime;

    HarnessFox() {
        super(null, null);
    }

    static final class Trail extends MobShell.Navigation {
        BlockPos targetBlock;

        Trail() {
        }

        @Override
        public BlockPos getTargetPos() {
            return this.targetBlock == null ? NOWHERE : this.targetBlock;
        }

        @Override
        public boolean moveTo(double x, double y, double z, double speed) {
            boolean found = super.moveTo(x, y, z, speed);
            if (found) {
                this.targetBlock = BlockPos.containing(x, y, z);
            }
            return found;
        }
    }

    static final class Hen extends Chicken {
        boolean alive;

        Hen() {
            super(null, null);
        }

        static Hen create(MobShell.Shell level, int id) {
            Hen hen = MobShell.allocate(Hen.class);
            MobShell.set(hen, Entity.class, "level", level);
            MobShell.set(hen, Entity.class, "id", id);
            MobShell.set(hen, Entity.class, "type", EntityTypes.CHICKEN);
            MobShell.set(hen, Entity.class, "dimensions", EntityDimensions.scalable(SIZE, SIZE));
            MobShell.set(hen, Entity.class, "eyeHeight", EYE);
            MobShell.set(hen, Entity.class, "uuid", new UUID(0L, id));
            hen.alive = true;
            level.entities.add(hen);
            return hen;
        }

        void moveTo(double x, double y, double z) {
            MobShell.place(this, x, y, z, SIZE, SIZE);
        }

        @Override
        public boolean isAlive() {
            return this.alive;
        }

        @Override
        public PlayerTeam getTeam() {
            return null;
        }

        @Override
        public double getVisibilityPercent(ServerLevel level, Entity targeting) {
            return 1.0;
        }
    }

    static HarnessFox create(MobShell.Shell level, long seed, int id, RandomSource script) {
        HarnessFox mob = MobShell.allocate(HarnessFox.class);
        MobShell.body(mob, level, id);
        MobShell.set(mob, Entity.class, "type", EntityTypes.FOX);
        MobShell.set(mob, Entity.class, "deltaMovement", Vec3.ZERO);
        MobShell.set(mob, Entity.class, "uuid", new UUID(0L, id));
        SynchedEntityData.Builder data = new SynchedEntityData.Builder(mob);
        mob.defineSynchedData(data);
        MobShell.set(mob, Entity.class, "entityData", data.build());
        mob.random = RandomSource.create(seed);
        MobShell.set(mob, Entity.class, "random", mob.random);
        mob.alive = true;
        mob.mouth = ItemStack.EMPTY;
        mob.events = new ArrayList<>();
        Trail trail = MobShell.allocate(Trail.class);
        MobShell.set(trail, PathNavigation.class, "level", level);
        trail.mover = mob;
        trail.events = mob.events;
        trail.script = script;
        trail.chases = true;
        mob.navigation = trail;
        mob.clearHome();
        mob.moveTo(0.5, 0.0, 0.5);
        level.entities.add(mob);
        return mob;
    }

    void install() {
        this.setPathfindingMalus(PathType.DAMAGING_IN_NEIGHBOR, 0.0F);
        this.setPathfindingMalus(PathType.DAMAGING, 0.0F);
        try {
            Constructor<?> move = Class.forName("net.minecraft.world.entity.animal.fox.Fox$FoxMoveControl").getDeclaredConstructor(Fox.class);
            move.setAccessible(true);
            this.moveControl = (MoveControl<?>) move.newInstance(this);
            this.lookControl = this.new FoxLookControl();
            this.jumpControl = new JumpControl(this);
            MobShell.set(this, Mob.class, "navigation", this.navigation);
            MobShell.set(this, Mob.class, "goalSelector", new GoalSelector());
            MobShell.set(this, Mob.class, "targetSelector", new GoalSelector());
            this.registerGoals();
            Method targets = Fox.class.getDeclaredMethod("setTargetGoals");
            targets.setAccessible(true);
            targets.invoke(this);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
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
            Field field = Fox.class.getDeclaredField(name);
            field.setAccessible(true);
            return field.get(name.startsWith("DATA_") ? null : this);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    @SuppressWarnings("unchecked")
    int flags() {
        return this.entityData.get((EntityDataAccessor<Byte>) this.field("DATA_FLAGS_ID")) & 255;
    }

    @SuppressWarnings("unchecked")
    void clearFlag(int flag) {
        this.entityData.set((EntityDataAccessor<Byte>) this.field("DATA_FLAGS_ID"), (byte) (this.flags() & ~flag));
    }

    @SuppressWarnings("unchecked")
    void trust(LivingEntity entity) {
        EntityDataAccessor<Optional<EntityReference<LivingEntity>>> slot =
            (EntityDataAccessor<Optional<EntityReference<LivingEntity>>>) this.field("DATA_TRUSTED_ID_0");
        this.entityData.set(slot, Optional.ofNullable(EntityReference.of(entity)));
    }

    float crouch() {
        return (float) this.field("crouchAmount");
    }

    void before() {
        LivingEntity target = this.getTarget();
        if (target == null || !target.isAlive()) {
            this.setIsCrouching(false);
            this.setIsInterested(false);
        }
        if (this.isSleeping()) {
            this.jumping = false;
            this.xxa = 0.0F;
            this.zza = 0.0F;
        }
    }

    void after(boolean thunder) {
        if (this.getTarget() != null || thunder) {
            this.clearFlag(SLEEPING);
        }
        if (this.isSleeping()) {
            this.setSitting(false);
        }
        float crouch = this.isCrouching() ? Math.min(this.crouch() + 0.2F, 5.0F) : 0.0F;
        MobShell.set(this, Fox.class, "crouchAmount", crouch);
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
        return attribute == Attributes.FOLLOW_RANGE ? 32.0 : 0.3;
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
    public double getFluidHeight(TagKey<Fluid> fluid) {
        return this.floating ? Double.POSITIVE_INFINITY : 0.0;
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
        return this.panic ? HarnessRabbit.PANIC : null;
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
        return Math.floorMod(pos.getX() * 7 + pos.getZ() * 13 + pos.getY() * 3, 11) - WALK_SHIFT;
    }

    @Override
    public Fox getBreedOffspring(ServerLevel level, AgeableMob partner) {
        this.events.add("breed " + partner.getId());
        return null;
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
    public void playSound(SoundEvent sound, float volume, float pitch) {
        this.events.add("sound " + sound.location().getPath());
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
