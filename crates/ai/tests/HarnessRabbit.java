import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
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
import net.minecraft.world.damagesource.DamageSource;
import net.minecraft.world.damagesource.DamageType;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.ai.control.LookControl;
import net.minecraft.world.entity.ai.control.StandardLookControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.goal.MeleeAttackGoal;
import net.minecraft.world.entity.ai.goal.target.HurtByTargetGoal;
import net.minecraft.world.entity.ai.goal.target.NearestAttackableTargetGoal;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.animal.Animal;
import net.minecraft.world.entity.animal.rabbit.Rabbit;
import net.minecraft.world.entity.animal.wolf.Wolf;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessRabbit extends Rabbit implements MobShell.Recorded {
    static final DamageSource PANIC = panicSource();
    RandomSource random;
    MobShell.Navigation navigation;
    List<String> events;
    double speedAttribute;
    boolean ground;
    boolean alive;
    boolean panic;
    boolean fire;
    boolean floating;
    boolean inLove;
    boolean evil;
    boolean panicking;
    int age;
    LivingEntity hurtBy;
    int hurtByTime;

    HarnessRabbit() {
        super(null, null);
    }

    static DamageSource panicSource() {
        try {
            ResourceKey<DamageType> key = ResourceKey.create(Registries.DAMAGE_TYPE, Identifier.withDefaultNamespace("harness"));
            Holder.Reference<DamageType> holder = Holder.Reference.createStandAlone(new HolderOwner<>() {
            }, key);
            Method bindTags = Holder.Reference.class.getDeclaredMethod("bindTags", java.util.Collection.class);
            bindTags.setAccessible(true);
            bindTags.invoke(holder, Set.of(DamageTypeTags.PANIC_CAUSES));
            return new DamageSource(holder);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    static HarnessRabbit create(MobShell.Shell level, long seed, int id) {
        HarnessRabbit rabbit = MobShell.allocate(HarnessRabbit.class);
        MobShell.body(rabbit, level, id);
        MobShell.set(rabbit, Entity.class, "type", EntityTypes.RABBIT);
        rabbit.random = RandomSource.create(seed);
        MobShell.set(rabbit, Entity.class, "random", rabbit.random);
        rabbit.alive = true;
        rabbit.events = new ArrayList<>();
        rabbit.navigation = MobShell.navigation(level, rabbit, rabbit.events);
        rabbit.speedAttribute = 0.3;
        rabbit.clearHome();
        rabbit.moveTo(0.5, 0.0, 0.5);
        level.entities.add(rabbit);
        return rabbit;
    }

    void install() {
        try {
            Class<?> moveClass = Class.forName("net.minecraft.world.entity.animal.rabbit.Rabbit$RabbitMoveControl");
            Constructor<?> move = moveClass.getDeclaredConstructor(Rabbit.class);
            move.setAccessible(true);
            this.moveControl = (MoveControl<?>) move.newInstance(this);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
        this.lookControl = new StandardLookControl(this);
        this.jumpControl = new Rabbit.RabbitJumpControl(this);
        MobShell.set(this, Mob.class, "navigation", this.navigation);
        MobShell.set(this, Mob.class, "goalSelector", new GoalSelector());
        MobShell.set(this, Mob.class, "targetSelector", new GoalSelector());
        this.registerGoals();
        this.setSpeedModifier(0.0);
    }

    void arm() {
        this.evil = true;
        this.navigation.chases = true;
        this.goalSelector.addGoal(4, new MeleeAttackGoal(this, 1.4, true));
        this.targetSelector.addGoal(1, new HurtByTargetGoal(this).setAlertOthers());
        this.targetSelector.addGoal(2, new NearestAttackableTargetGoal<>(this, Player.class, true));
        this.targetSelector.addGoal(2, new NearestAttackableTargetGoal<>(this, Wolf.class, true));
    }

    GoalSelector targets() {
        return this.targetSelector;
    }

    @Override
    public List<String> events() {
        return this.events;
    }

    Object field(String name) {
        try {
            Field field = Rabbit.class.getDeclaredField(name);
            field.setAccessible(true);
            return field.get(this);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    void countJump() {
        int ticks = (int) this.field("jumpTicks");
        int duration = (int) this.field("jumpDuration");
        if (ticks != duration) {
            MobShell.set(this, Rabbit.class, "jumpTicks", ticks + 1);
        } else if (duration != 0) {
            MobShell.set(this, Rabbit.class, "jumpTicks", 0);
            MobShell.set(this, Rabbit.class, "jumpDuration", 0);
            this.setJumping(false);
        }
    }

    boolean canJump() {
        return ((Rabbit.RabbitJumpControl) this.jumpControl).canJump();
    }

    LookControl look() {
        return this.lookControl;
    }

    MoveControl<?> move() {
        return this.moveControl;
    }

    GoalSelector goals() {
        return this.goalSelector;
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
        if (attribute == Attributes.FOLLOW_RANGE) {
            return 16.0;
        }
        return attribute == Attributes.TEMPT_RANGE ? 10.0 : this.speedAttribute;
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
        return this.floating;
    }

    @Override
    public boolean isOnFire() {
        return this.fire;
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
        return this.panicking;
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
    public Rabbit.Variant getVariant() {
        return this.evil ? Rabbit.Variant.EVIL : Rabbit.Variant.BROWN;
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
    public ItemStack getMainHandItem() {
        return ItemStack.EMPTY;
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
