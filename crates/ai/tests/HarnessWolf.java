import java.util.ArrayList;
import java.util.EnumMap;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.InteractionHand;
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
import net.minecraft.world.entity.ai.navigation.GroundPathNavigation;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.ai.sensing.Sensing;
import net.minecraft.world.entity.animal.wolf.Wolf;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.pathfinder.Node;
import net.minecraft.world.level.pathfinder.Path;
import net.minecraft.world.level.pathfinder.PathType;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessWolf extends Wolf {
    RandomSource random;
    Hunt navigation;
    List<String> events;
    boolean ground;
    boolean water;
    boolean tame;
    boolean sitting;
    boolean leashed;
    long angerEnd;
    LivingEntity owner;
    LivingEntity hurtBy;
    int hurtByTime;

    HarnessWolf() {
        super(null, null);
    }

    static HarnessWolf create(MobShell.Shell level, long seed, int id, RandomSource script) {
        HarnessWolf mob = MobShell.allocate(HarnessWolf.class);
        MobShell.set(mob, Entity.class, "level", level);
        MobShell.set(mob, Entity.class, "id", id);
        MobShell.set(mob, Entity.class, "type", EntityTypes.WOLF);
        MobShell.set(mob, Entity.class, "dimensions", EntityDimensions.scalable(0.6F, 0.85F));
        MobShell.set(mob, Entity.class, "eyeHeight", 0.68F);
        MobShell.set(mob, Entity.class, "deltaMovement", Vec3.ZERO);
        MobShell.set(mob, Mob.class, "pathfindingMalus", new EnumMap<>(PathType.class));
        MobShell.set(mob, Mob.class, "sensing", new Sensing(mob));
        mob.random = RandomSource.create(seed);
        MobShell.set(mob, Entity.class, "random", mob.random);
        mob.events = new ArrayList<>();
        mob.angerEnd = -1L;
        mob.navigation = MobShell.allocate(Hunt.class);
        MobShell.set(mob.navigation, PathNavigation.class, "level", level);
        mob.navigation.mob = mob;
        mob.navigation.script = script;
        mob.clearHome();
        mob.moveTo(0.5, 0.0, 0.5);
        mob.lookControl = new StandardLookControl(mob);
        mob.moveControl = new MoveControl<>(mob);
        mob.jumpControl = new JumpControl(mob);
        MobShell.set(mob, Mob.class, "navigation", mob.navigation);
        MobShell.set(mob, Mob.class, "goalSelector", new GoalSelector());
        MobShell.set(mob, Mob.class, "targetSelector", new GoalSelector());
        mob.registerGoals();
        return mob;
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
        MobShell.place(this, x, y, z, 0.6F, 0.85F);
    }

    @Override
    public RandomSource getRandom() {
        return this.random;
    }

    @Override
    public double getAttributeValue(Holder<Attribute> attribute) {
        return attribute == Attributes.FOLLOW_RANGE ? 16.0 : 0.3;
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
    public boolean mayBeLeashed() {
        return this.leashed;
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
    public void setIsInterested(boolean value) {
        this.events.add("interested " + value);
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

    static final class Hunt extends GroundPathNavigation {
        HarnessWolf mob;
        RandomSource script;
        boolean navigating;
        Vec3 target;
        double speed;

        Hunt() {
            super(null, null);
        }

        @Override
        public boolean isDone() {
            return !this.navigating;
        }

        @Override
        public void stop() {
            this.navigating = false;
            this.mob.events.add("stop");
        }

        @Override
        public void setCanFloat(boolean canFloat) {
        }

        @Override
        public Path createPath(Entity entity, int reach) {
            boolean found = this.script.nextInt(4) != 0;
            this.mob.events.add("createPath " + entity.getId() + " " + reach + " " + found);
            this.target = entity.position();
            return found ? new Path(List.of(new Node(0, 0, 0)), entity.blockPosition(), true) : null;
        }

        @Override
        public boolean moveTo(Path path, double speed) {
            this.navigating = path != null;
            this.speed = speed;
            this.mob.events.add("follow " + (path != null) + " " + MobShell.bits(speed));
            return path != null;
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
            this.mob.events.add("moveToEntity " + entity.getId() + " " + MobShell.bits(speed) + " " + found);
            return found;
        }

        @Override
        public boolean moveTo(Entity entity, int reach, double speed) {
            boolean found = this.go(entity.position(), speed);
            this.mob.events.add("moveToEntity " + entity.getId() + " " + reach + " " + MobShell.bits(speed) + " " + found);
            return found;
        }

        @Override
        public boolean moveTo(double x, double y, double z, double speed) {
            boolean found = this.go(new Vec3(x, y, z), speed);
            this.mob.events.add("moveTo " + MobShell.bits(x) + " " + MobShell.bits(y) + " " + MobShell.bits(z) + " " + MobShell.bits(speed) + " " + found);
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
                this.mob.getMoveControl().setWantedPosition(this.target.x, this.target.y, this.target.z, this.speed);
            }
        }
    }
}
