import java.util.ArrayList;
import java.util.EnumMap;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.ai.control.FlyingMoveControl;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.StandardLookControl;
import net.minecraft.world.entity.ai.goal.FloatGoal;
import net.minecraft.world.entity.ai.goal.FollowMobGoal;
import net.minecraft.world.entity.ai.goal.FollowOwnerGoal;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.goal.LandOnOwnersShoulderGoal;
import net.minecraft.world.entity.ai.goal.LookAtPlayerGoal;
import net.minecraft.world.entity.ai.goal.SitWhenOrderedToGoal;
import net.minecraft.world.entity.ai.goal.WaterAvoidingRandomFlyingGoal;
import net.minecraft.world.entity.ai.navigation.FlyingPathNavigation;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.ai.sensing.Sensing;
import net.minecraft.world.entity.animal.parrot.Parrot;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.pathfinder.PathType;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessParrot extends Parrot implements MobShell.Recorded {
    static final float WIDTH = 0.5F;
    static final float HEIGHT = 0.9F;
    RandomSource random;
    Flight navigation;
    List<String> events;
    boolean ground;
    boolean water;
    boolean tame;
    boolean sitting;
    boolean leashed;
    boolean weightless;
    boolean shoulderReady;
    boolean shoulderAccepts;
    float waterMalus;
    LivingEntity owner;

    HarnessParrot() {
        super(null, null);
    }

    static HarnessParrot create(MobShell.Shell level, long seed, int id, RandomSource script) {
        HarnessParrot mob = MobShell.allocate(HarnessParrot.class);
        MobShell.set(mob, Entity.class, "level", level);
        MobShell.set(mob, Entity.class, "id", id);
        MobShell.set(mob, Entity.class, "type", EntityTypes.PARROT);
        MobShell.set(mob, Entity.class, "dimensions", EntityDimensions.scalable(WIDTH, HEIGHT));
        MobShell.set(mob, Entity.class, "eyeHeight", 0.54F);
        MobShell.set(mob, Entity.class, "deltaMovement", Vec3.ZERO);
        MobShell.set(mob, Mob.class, "pathfindingMalus", new EnumMap<>(PathType.class));
        MobShell.set(mob, Mob.class, "sensing", new Sensing(mob));
        mob.random = RandomSource.create(seed);
        MobShell.set(mob, Entity.class, "random", mob.random);
        mob.events = new ArrayList<>();
        mob.waterMalus = PathType.WATER.getMalus();
        mob.navigation = MobShell.allocate(Flight.class);
        MobShell.set(mob.navigation, PathNavigation.class, "level", level);
        MobShell.set(mob.navigation, PathNavigation.class, "mob", mob);
        mob.navigation.parrot = mob;
        mob.navigation.script = script;
        mob.clearHome();
        mob.moveTo(0.5, 0.0, 0.5);
        mob.lookControl = new StandardLookControl(mob);
        mob.moveControl = new FlyingMoveControl<>(mob, 10, false);
        mob.jumpControl = new JumpControl(mob);
        MobShell.set(mob, Mob.class, "navigation", mob.navigation);
        MobShell.set(mob, Mob.class, "goalSelector", new GoalSelector());
        MobShell.set(mob, Mob.class, "targetSelector", new GoalSelector());
        level.entities.add(mob);
        return mob;
    }

    void install() {
        this.goalSelector.addGoal(0, new FloatGoal(this));
        this.goalSelector.addGoal(1, new LookAtPlayerGoal(this, Player.class, 8.0F));
        this.goalSelector.addGoal(2, new SitWhenOrderedToGoal(this));
        this.goalSelector.addGoal(2, new FollowOwnerGoal(this, 1.0, 5.0F, 1.0F));
        this.goalSelector.addGoal(2, new WaterAvoidingRandomFlyingGoal(this, 1.0));
        this.goalSelector.addGoal(3, new LandOnOwnersShoulderGoal(this));
        this.goalSelector.addGoal(3, new FollowMobGoal(this, 1.0, 3.0F, 7.0F));
    }

    @Override
    public List<String> events() {
        return this.events;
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
        MobShell.place(this, x, y, z, WIDTH, HEIGHT);
    }

    @Override
    public RandomSource getRandom() {
        return this.random;
    }

    @Override
    public double getAttributeValue(Holder<Attribute> attribute) {
        if (attribute == Attributes.FLYING_SPEED) {
            return 0.4F;
        }
        return attribute == Attributes.FOLLOW_RANGE ? 16.0 : 0.2F;
    }

    @Override
    public float getPathfindingMalus(PathType type) {
        if (type == PathType.WATER) {
            return this.waterMalus;
        }
        return type == PathType.BLOCKED ? -1.0F : 0.0F;
    }

    @Override
    public void setPathfindingMalus(PathType type, float malus) {
        if (type == PathType.WATER) {
            this.waterMalus = malus;
        }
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
    public boolean isShiftKeyDown() {
        return false;
    }

    @Override
    public boolean isInvisible() {
        return false;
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
    public boolean isAlive() {
        return true;
    }

    @Override
    public boolean isPassenger() {
        return false;
    }

    @Override
    public boolean isLeashed() {
        return this.leashed;
    }

    @Override
    public boolean mayBeLeashed() {
        return this.leashed;
    }

    @Override
    public ItemStack getMainHandItem() {
        return ItemStack.EMPTY;
    }

    @Override
    public PlayerTeam getTeam() {
        return null;
    }

    @Override
    public boolean isTame() {
        return this.tame;
    }

    @Override
    public boolean isInSittingPose() {
        return this.sitting;
    }

    @Override
    public void setInSittingPose(boolean value) {
        this.sitting = value;
        this.events.add("sitting " + value);
    }

    @Override
    public LivingEntity getOwner() {
        return this.owner;
    }

    @Override
    public boolean canSitOnShoulder() {
        return this.shoulderReady;
    }

    @Override
    public boolean setEntityOnShoulder(ServerPlayer player) {
        this.events.add("shoulder " + player.getId() + " " + this.shoulderAccepts);
        return this.shoulderAccepts;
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

    static final class Flight extends FlyingPathNavigation {
        HarnessParrot parrot;
        RandomSource script;
        boolean navigating;
        Vec3 target;
        double speed;

        Flight() {
            super(null, null);
        }

        @Override
        public boolean isDone() {
            return !this.navigating;
        }

        @Override
        public void stop() {
            this.navigating = false;
            this.parrot.events.add("stop");
        }

        @Override
        public void setCanFloat(boolean canFloat) {
        }

        boolean go(Vec3 target, double speed) {
            boolean found = this.script.nextInt(5) != 0;
            this.navigating = found;
            this.target = target;
            this.speed = speed;
            return found;
        }

        @Override
        public boolean moveTo(Entity entity, double speed) {
            boolean found = this.go(entity.position(), speed);
            this.parrot.events.add("moveToEntity " + entity.getId() + " " + MobShell.bits(speed) + " " + found);
            return found;
        }

        @Override
        public boolean moveTo(double x, double y, double z, double speed) {
            boolean found = this.go(new Vec3(x, y, z), speed);
            this.parrot.events.add("moveTo " + MobShell.bits(x) + " " + MobShell.bits(y) + " " + MobShell.bits(z) + " " + MobShell.bits(speed) + " " + found);
            return found;
        }

        @Override
        public void tick() {
            if (!this.navigating) {
                return;
            }
            if (this.script.nextInt(10) == 0) {
                this.navigating = false;
            } else {
                this.parrot.getMoveControl().setWantedPosition(this.target.x, this.target.y, this.target.z, this.speed);
            }
        }
    }
}
