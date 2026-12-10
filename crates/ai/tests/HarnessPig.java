import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.LookControl;
import net.minecraft.world.entity.ai.control.StandardLookControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.animal.Animal;
import net.minecraft.world.entity.animal.pig.Pig;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;

final class HarnessPig extends Pig implements MobShell.Recorded {
    RandomSource random;
    MobShell.Navigation navigation;
    List<String> events;
    double speedAttribute;
    float step;
    boolean ground;
    boolean alive;
    boolean panic;
    boolean fire;
    boolean floating;
    boolean inLove;
    boolean panicking;
    int age;
    boolean water;
    boolean eyeWater;
    boolean weightless;
    double flyingSpeed;
    double followRange;
    boolean brainy;
    LivingEntity rider;
    boolean invisible;
    boolean leaper;
    float jumpBoost;

    HarnessPig() {
        super(null, null);
    }

    @Override
    public List<String> events() {
        return this.events;
    }

    void install() {
        this.lookControl = new StandardLookControl(this);
        this.moveControl = new MoveControl<>(this);
        this.jumpControl = new JumpControl(this);
        MobShell.set(this, net.minecraft.world.entity.Mob.class, "navigation", this.navigation);
        MobShell.set(this, net.minecraft.world.entity.Mob.class, "goalSelector", new GoalSelector());
        MobShell.set(this, net.minecraft.world.entity.Mob.class, "targetSelector", new GoalSelector());
    }

    void steer(MoveControl<?> move, LookControl look) {
        this.moveControl = move;
        this.lookControl = look;
    }

    LookControl look() {
        return this.lookControl;
    }

    MoveControl<?> move() {
        return this.moveControl;
    }

    JumpControl jump() {
        return this.jumpControl;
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
    @SuppressWarnings("unchecked")
    protected void customServerAiStep(ServerLevel level) {
        if (this.brainy) {
            ((net.minecraft.world.entity.ai.Brain<HarnessPig>) (Object) this.getBrain()).tick(level, this);
        }
        super.customServerAiStep(level);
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
    public void swingForAttack(net.minecraft.world.InteractionHand hand) {
        this.events.add("swing");
    }

    @Override
    public net.minecraft.world.item.ItemStack getItemBySlot(net.minecraft.world.entity.EquipmentSlot slot) {
        return net.minecraft.world.item.ItemStack.EMPTY;
    }

    @Override
    public net.minecraft.world.scores.PlayerTeam getTeam() {
        return null;
    }

    @Override
    public RandomSource getRandom() {
        return this.random;
    }

    @Override
    public void setPose(Pose pose) {
        if (!this.leaper) {
            super.setPose(pose);
            return;
        }
        this.events.add("pose " + pose);
    }

    @Override
    public void setDiscardFriction(boolean discardFriction) {
        if (!this.leaper) {
            super.setDiscardFriction(discardFriction);
            return;
        }
        this.events.add("friction " + discardFriction);
    }

    @Override
    public EntityDimensions getDefaultDimensions(Pose pose) {
        if (this.leaper && pose == Pose.LONG_JUMPING) {
            return EntityDimensions.scalable(0.9F, 0.9F).scale(0.7F);
        }
        return super.getDefaultDimensions(pose);
    }

    @Override
    public float getJumpBoostPower() {
        return this.leaper ? this.jumpBoost : super.getJumpBoostPower();
    }

    @Override
    protected double getDefaultGravity() {
        return this.leaper ? 0.08 : super.getDefaultGravity();
    }

    @Override
    public double getAttributeValue(Holder<Attribute> attribute) {
        if (this.leaper && attribute == Attributes.JUMP_STRENGTH) {
            return 0.42;
        }
        if (attribute == Attributes.FLYING_SPEED) {
            return this.flyingSpeed;
        }
        if (attribute == Attributes.FOLLOW_RANGE && this.followRange > 0.0) {
            return this.followRange;
        }
        return attribute == Attributes.TEMPT_RANGE ? 10.0 : this.speedAttribute;
    }

    @Override
    public boolean isEyeInFluid(TagKey<Fluid> fluid) {
        return this.eyeWater;
    }

    @Override
    public boolean isNoGravity() {
        return this.weightless;
    }

    @Override
    public void setNoGravity(boolean noGravity) {
        this.weightless = noGravity;
    }

    @Override
    public float maxUpStep() {
        return this.step;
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
        return this.water;
    }

    @Override
    public boolean isSilent() {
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
    public boolean isDeadOrDying() {
        return !this.alive;
    }

    @Override
    public boolean isInLove() {
        return this.inLove;
    }

    @Override
    public boolean isPanicking() {
        if (this.brainy) {
            return super.isPanicking();
        }
        return this.panicking;
    }

    @Override
    public int getAge() {
        return this.age;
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
    public void ate() {
        this.events.add("ate");
    }

    @Override
    public LivingEntity getControllingPassenger() {
        return this.rider;
    }

    @Override
    public boolean isInvisible() {
        return this.invisible;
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
