import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.damagesource.DamageSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.StandardLookControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.animal.fish.AbstractFish;
import net.minecraft.world.entity.animal.fish.AbstractSchoolingFish;
import net.minecraft.world.entity.animal.fish.Cod;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.pathfinder.PathType;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessCod extends Cod implements MobShell.Recorded {
    RandomSource random;
    Swimming navigation;
    List<String> events;
    boolean alive;
    boolean panic;
    boolean water;
    boolean eyeWater;

    HarnessCod() {
        super(null, null);
    }

    static final class Swimming extends MobShell.Navigation {
        @Override
        public boolean isStableDestination(BlockPos pos) {
            return !this.level.getBlockState(pos).isSolidRender();
        }
    }

    static HarnessCod create(MobShell.Shell level, long seed, int id) {
        HarnessCod cod = MobShell.allocate(HarnessCod.class);
        MobShell.body(cod, level, id);
        MobShell.set(cod, Entity.class, "type", EntityTypes.COD);
        cod.random = RandomSource.create(seed);
        MobShell.set(cod, Entity.class, "random", cod.random);
        MobShell.set(cod, Entity.class, "deltaMovement", Vec3.ZERO);
        MobShell.set(cod, AbstractSchoolingFish.class, "schoolSize", 1);
        cod.alive = true;
        cod.events = new ArrayList<>();
        Swimming navigation = MobShell.allocate(Swimming.class);
        MobShell.set(navigation, PathNavigation.class, "level", level);
        navigation.mover = cod;
        navigation.events = cod.events;
        cod.navigation = navigation;
        cod.clearHome();
        cod.moveTo(0.5, 2.0, 0.5);
        level.entities.add(cod);
        return cod;
    }

    void install() {
        try {
            Class<?> moveClass = Class.forName("net.minecraft.world.entity.animal.fish.AbstractFish$FishMoveControl");
            Constructor<?> move = moveClass.getDeclaredConstructor(AbstractFish.class);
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
    public List<String> events() {
        return this.events;
    }

    Object school(String name) {
        try {
            Field field = AbstractSchoolingFish.class.getDeclaredField(name);
            field.setAccessible(true);
            return field.get(this);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    int leaderId() {
        Object leader = this.school("leader");
        return leader == null ? -1 : ((Entity) leader).getId();
    }

    int size() {
        return (int) this.school("schoolSize");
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
        return 0.7;
    }

    @Override
    public float getPathfindingMalus(PathType type) {
        return type == PathType.BLOCKED ? -1.0F : 0.0F;
    }

    @Override
    public boolean onGround() {
        return false;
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
        return this.alive;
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
