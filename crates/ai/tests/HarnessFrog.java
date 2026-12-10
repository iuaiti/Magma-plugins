import java.lang.reflect.Constructor;
import java.util.List;
import java.util.Optional;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.Pose;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.LookControl;
import net.minecraft.world.entity.ai.control.SmoothSwimmingMoveControl;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.animal.Animal;
import net.minecraft.world.entity.animal.frog.Frog;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessFrog extends Frog implements MobShell.Recorded {
    RandomSource random;
    MobShell.Navigation navigation;
    List<String> events;
    double speedAttribute;
    float step;
    boolean ground;
    boolean water;
    boolean eyeWater;
    boolean weightless;
    boolean inLove;
    float jumpBoost;
    Pose pose = Pose.STANDING;
    int tongue = -1;

    HarnessFrog() {
        super(null, null);
    }

    @Override
    public List<String> events() {
        return this.events;
    }

    void install() throws ReflectiveOperationException {
        Class<?> look = Class.forName("net.minecraft.world.entity.animal.frog.Frog$FrogLookControl");
        Constructor<?> constructor = look.getDeclaredConstructor(Frog.class, Mob.class);
        constructor.setAccessible(true);
        this.lookControl = (LookControl) constructor.newInstance(this, this);
        this.moveControl = new SmoothSwimmingMoveControl<>(this, 85, 10, 0.02F, 0.1F, true);
        this.jumpControl = new JumpControl(this);
        MobShell.set(this, Mob.class, "navigation", this.navigation);
        MobShell.set(this, Mob.class, "goalSelector", new GoalSelector());
        MobShell.set(this, Mob.class, "targetSelector", new GoalSelector());
    }

    boolean jumpingNow() {
        return this.jumping;
    }

    void think() {
        this.serverAiStep();
    }

    void moveTo(double x, double y, double z) {
        MobShell.place(this, x, y, z, 0.9F, 0.9F);
    }

    @Override
    public void setTongueTarget(Entity target) {
        this.tongue = target.getId();
        this.events.add("tongue " + target.getId());
    }

    @Override
    public void eraseTongueTarget() {
        this.tongue = -1;
        this.events.add("tongue -");
    }

    @Override
    public Optional<Entity> getTongueTarget() {
        for (Entity entity : ((MobShell.Shell) this.level()).entities) {
            if (entity.getId() == this.tongue) {
                return Optional.of(entity);
            }
        }
        return Optional.empty();
    }

    @Override
    public Pose getPose() {
        return this.pose;
    }

    @Override
    public void setPose(Pose pose) {
        this.pose = pose;
        this.events.add("pose " + pose);
    }

    @Override
    public void setDiscardFriction(boolean discardFriction) {
        this.events.add("friction " + discardFriction);
    }

    @Override
    public boolean doHurtTarget(ServerLevel level, Entity target) {
        this.events.add("hurt " + target.getId());
        return true;
    }

    @Override
    public boolean isShiftKeyDown() {
        return false;
    }

    @Override
    public ItemStack getItemBySlot(EquipmentSlot slot) {
        return ItemStack.EMPTY;
    }

    @Override
    public PlayerTeam getTeam() {
        return null;
    }

    @Override
    public RandomSource getRandom() {
        return this.random;
    }

    @Override
    public float getJumpBoostPower() {
        return this.jumpBoost;
    }

    @Override
    protected double getDefaultGravity() {
        return 0.08;
    }

    @Override
    public double getAttributeValue(Holder<Attribute> attribute) {
        if (attribute == Attributes.JUMP_STRENGTH) {
            return 0.42;
        }
        if (attribute == Attributes.FOLLOW_RANGE) {
            return 35.0;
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
    public boolean isInWater() {
        return this.water;
    }

    @Override
    public boolean isInLiquid() {
        return this.isInWater() || this.isInLava();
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
    public boolean isOnFire() {
        return false;
    }

    @Override
    public boolean isAlive() {
        return true;
    }

    @Override
    public boolean isInLove() {
        return this.inLove;
    }

    @Override
    public int getAge() {
        return 0;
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
    public LivingEntity getControllingPassenger() {
        return null;
    }

    @Override
    public boolean isInvisible() {
        return false;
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
