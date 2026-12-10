import java.util.ArrayList;
import java.util.EnumMap;
import java.util.List;
import net.minecraft.core.Holder;
import net.minecraft.core.BlockPos;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.LookControl;
import net.minecraft.world.entity.ai.control.StandardLookControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.ai.sensing.Sensing;
import net.minecraft.world.entity.animal.Animal;
import net.minecraft.world.entity.monster.Strider;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.pathfinder.PathType;

final class HarnessStrider extends Strider {
    RandomSource random;
    MobShell.Navigation navigation;
    List<String> events;
    boolean ground;
    boolean alive;
    boolean panic;
    boolean floating;
    boolean inLove;
    boolean panicking;
    boolean lava;
    int age;

    HarnessStrider() {
        super(null, null);
    }

    static HarnessStrider create(MobShell.Shell level, long seed, int id) {
        HarnessStrider mob = MobShell.allocate(HarnessStrider.class);
        MobShell.set(mob, Entity.class, "level", level);
        MobShell.set(mob, Entity.class, "id", id);
        MobShell.set(mob, Entity.class, "dimensions", EntityDimensions.scalable(0.9F, 0.9F));
        MobShell.set(mob, Entity.class, "eyeHeight", 0.765F);
        MobShell.set(mob, Mob.class, "pathfindingMalus", new EnumMap<>(PathType.class));
        MobShell.set(mob, Mob.class, "sensing", new Sensing(mob));
        mob.random = RandomSource.create(seed);
        mob.alive = true;
        mob.events = new ArrayList<>();
        mob.navigation = MobShell.allocate(MobShell.Navigation.class);
        MobShell.set(mob.navigation, PathNavigation.class, "level", level);
        mob.navigation.events = mob.events;
        mob.navigation.mover = mob;
        mob.clearHome();
        mob.moveTo(0.5, 0.0, 0.5);
        mob.lookControl = new StandardLookControl(mob);
        mob.moveControl = new MoveControl<>(mob);
        mob.jumpControl = new JumpControl(mob);
        MobShell.set(mob, Mob.class, "navigation", mob.navigation);
        MobShell.set(mob, Mob.class, "goalSelector", new GoalSelector());
        MobShell.set(mob, Mob.class, "targetSelector", new GoalSelector());
        level.entities.add(mob);
        return mob;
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
        return attribute == Attributes.TEMPT_RANGE ? 10.0 : 0.175;
    }

    @Override
    public float maxUpStep() {
        return 0.6F;
    }

    @Override
    public float getPathfindingMalus(PathType type) {
        return type == PathType.BLOCKED ? -1.0F : 0.0F;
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
        return this.lava;
    }

    @Override
    public boolean isFluidDeepEnoughToSwim(TagKey<Fluid> fluid) {
        return this.floating;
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
    public Entity getFirstPassenger() {
        return null;
    }

    @Override
    public PathNavigation getNavigation() {
        return this.navigation;
    }
}
