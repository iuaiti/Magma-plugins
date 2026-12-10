import java.util.ArrayList;
import java.util.List;
import net.minecraft.core.Holder;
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
import net.minecraft.world.entity.monster.Ghast;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessGhast extends Ghast implements MobShell.Recorded {
    static final float SIZE = 4.0F;
    RandomSource random;
    MobShell.Navigation navigation;
    List<String> events;

    HarnessGhast() {
        super(null, null);
    }

    static HarnessGhast create(MobShell.Shell level, long seed, int id, RandomSource script) {
        HarnessGhast mob = MobShell.allocate(HarnessGhast.class);
        MobShell.body(mob, level, id);
        MobShell.set(mob, Entity.class, "type", EntityTypes.GHAST);
        MobShell.set(mob, Entity.class, "dimensions", EntityDimensions.scalable(SIZE, SIZE));
        MobShell.set(mob, Entity.class, "eyeHeight", 2.6F);
        MobShell.set(mob, Entity.class, "deltaMovement", Vec3.ZERO);
        mob.random = RandomSource.create(seed);
        MobShell.set(mob, Entity.class, "random", mob.random);
        mob.events = new ArrayList<>();
        mob.navigation = MobShell.navigation(level, mob, mob.events);
        mob.navigation.script = script;
        mob.clearHome();
        mob.lookControl = new StandardLookControl(mob);
        mob.moveControl = new Ghast.GhastMoveControl<>(mob, false, () -> false);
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

    GoalSelector goals() {
        return this.goalSelector;
    }

    GoalSelector targets() {
        return this.targetSelector;
    }

    MoveControl<?> move() {
        return this.moveControl;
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
            return 100.0;
        }
        return attribute == Attributes.FLYING_SPEED ? 0.06 : 0.7;
    }

    @Override
    public boolean onGround() {
        return false;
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
    public boolean isPassenger() {
        return false;
    }

    @Override
    public boolean isSilent() {
        return false;
    }

    @Override
    public PlayerTeam getTeam() {
        return null;
    }

    @Override
    public void setCharging(boolean charging) {
        this.events.add("charging " + charging);
    }

    @Override
    public boolean hasLineOfSight(Entity target) {
        return Math.floorMod(target.getId() * 7 + (int) Math.floor(target.getX()), 3) != 0;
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
