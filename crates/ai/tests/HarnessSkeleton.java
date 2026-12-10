import java.lang.reflect.Constructor;
import java.util.ArrayList;
import java.util.EnumMap;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.Attributes;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.StandardLookControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.goal.MeleeAttackGoal;
import net.minecraft.world.entity.ai.goal.RangedBowAttackGoal;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.ai.sensing.Sensing;
import net.minecraft.world.entity.monster.skeleton.AbstractSkeleton;
import net.minecraft.world.entity.monster.skeleton.Skeleton;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.LevelReader;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.level.pathfinder.PathType;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessSkeleton extends Skeleton {
    RandomSource random;
    HarnessZombie.Hunt navigation;
    List<String> events;
    boolean ground;
    boolean bow;
    boolean helmet;
    boolean fire;
    boolean using;
    int usingTicks;
    LivingEntity hurtBy;
    int hurtByTime;

    HarnessSkeleton() {
        super(null, null);
    }

    static HarnessSkeleton create(MobShell.Shell level, long seed, int id, RandomSource script) {
        HarnessSkeleton mob = MobShell.allocate(HarnessSkeleton.class);
        MobShell.set(mob, Entity.class, "level", level);
        MobShell.set(mob, Entity.class, "id", id);
        MobShell.set(mob, Entity.class, "type", EntityTypes.SKELETON);
        MobShell.set(mob, Entity.class, "dimensions", EntityDimensions.scalable(0.6F, 1.99F));
        MobShell.set(mob, Entity.class, "eyeHeight", 1.74F);
        MobShell.set(mob, Mob.class, "pathfindingMalus", new EnumMap<>(PathType.class));
        MobShell.set(mob, Mob.class, "sensing", new Sensing(mob));
        mob.random = RandomSource.create(seed);
        mob.events = new ArrayList<>();
        mob.navigation = MobShell.allocate(HarnessZombie.Hunt.class);
        MobShell.set(mob.navigation, PathNavigation.class, "level", level);
        mob.navigation.mob = mob;
        mob.navigation.events = mob.events;
        mob.navigation.script = script;
        mob.clearHome();
        mob.moveTo(0.5, 0.0, 0.5);
        mob.lookControl = new StandardLookControl(mob);
        mob.moveControl = new MoveControl<>(mob);
        mob.jumpControl = new JumpControl(mob);
        MobShell.set(mob, Mob.class, "navigation", mob.navigation);
        MobShell.set(mob, Mob.class, "goalSelector", new GoalSelector());
        MobShell.set(mob, Mob.class, "targetSelector", new GoalSelector());
        MobShell.set(mob, AbstractSkeleton.class, "bowGoal", new RangedBowAttackGoal<>(mob, 1.0, 20, 15.0F));
        MobShell.set(mob, AbstractSkeleton.class, "meleeGoal", melee(mob));
        mob.registerGoals();
        mob.reassessWeaponGoal();
        return mob;
    }

    static MeleeAttackGoal melee(HarnessSkeleton mob) {
        try {
            Constructor<?> constructor = Class.forName("net.minecraft.world.entity.monster.skeleton.AbstractSkeleton$1").getDeclaredConstructors()[0];
            constructor.setAccessible(true);
            Class<?>[] types = constructor.getParameterTypes();
            Object[] arguments = new Object[types.length];
            for (int index = 0; index < types.length; index++) {
                arguments[index] = types[index] == double.class ? (Object) 1.2 : types[index] == boolean.class ? (Object) false : mob;
            }
            return (MeleeAttackGoal) constructor.newInstance(arguments);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    String label(Object goal) {
        String name = goal.getClass().getSimpleName();
        return switch (name) {
            case "RestrictSunGoal" -> "restrictSun";
            case "FleeSunGoal" -> "fleeSun";
            case "AvoidEntityGoal" -> "avoid";
            case "WaterAvoidingRandomStrollGoal" -> "stroll";
            case "LookAtPlayerGoal" -> "lookAtPlayer";
            case "RandomLookAroundGoal" -> "lookAround";
            case "RangedBowAttackGoal" -> "bow";
            case "HurtByTargetGoal" -> "hurtBy";
            case "NearestAttackableTargetGoal" -> "nearest";
            default -> "melee";
        };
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
        if (this.using) {
            this.usingTicks++;
        }
        this.serverAiStep();
    }

    void moveTo(double x, double y, double z) {
        MobShell.place(this, x, y, z, 0.6F, 1.99F);
    }

    static ItemStack stack(net.minecraft.world.item.Item item) {
        ItemStack stack = MobShell.allocate(ItemStack.class);
        MobShell.set(stack, ItemStack.class, "item", item.builtInRegistryHolder());
        MobShell.set(stack, ItemStack.class, "count", 1);
        return stack;
    }

    @Override
    public ItemStack getItemBySlot(EquipmentSlot slot) {
        return switch (slot) {
            case MAINHAND -> this.bow ? stack(Items.BOW) : ItemStack.EMPTY;
            case HEAD -> this.helmet ? stack(Items.LEATHER_HELMET) : ItemStack.EMPTY;
            default -> ItemStack.EMPTY;
        };
    }

    @Override
    public boolean isUsingItem() {
        return this.using;
    }

    @Override
    public int getTicksUsingItem() {
        return this.using ? this.usingTicks : 0;
    }

    @Override
    public void startUsingItem(InteractionHand hand) {
        if (this.using) {
            return;
        }
        this.using = true;
        this.usingTicks = 0;
        this.events.add("startUsing " + hand);
    }

    @Override
    public void stopUsingItem() {
        this.using = false;
        this.usingTicks = 0;
        this.events.add("stopUsing");
    }

    @Override
    public void performRangedAttack(LivingEntity target, float power) {
        this.events.add("shoot " + target.getId() + " " + Integer.toString(Float.floatToRawIntBits(power)));
    }

    @Override
    public boolean isOnFire() {
        return this.fire;
    }

    @Override
    public RandomSource getRandom() {
        return this.random;
    }

    @Override
    public double getAttributeValue(Holder<Attribute> attribute) {
        return attribute == Attributes.FOLLOW_RANGE ? 35.0 : 0.25;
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
        return false;
    }

    @Override
    public boolean isAlive() {
        return true;
    }

    @Override
    public PlayerTeam getTeam() {
        return null;
    }

    @Override
    public boolean hasLineOfSight(Entity target) {
        return Math.floorMod(target.getId() * 7 + (int) Math.floor(target.getX()), 3) != 0;
    }

    @Override
    public float getWalkTargetValue(BlockPos pos, LevelReader level) {
        return Math.floorMod(pos.getX() * 7 + pos.getZ() * 13 + pos.getY() * 3, 11) - 5;
    }

    @Override
    public boolean isWithinMeleeAttackRange(LivingEntity target) {
        double dx = target.getX() - this.getX();
        double dz = target.getZ() - this.getZ();
        return dx * dx + dz * dz < 4.0;
    }

    @Override
    public boolean doHurtTarget(net.minecraft.server.level.ServerLevel level, Entity target) {
        this.events.add("hurt " + target.getId());
        return true;
    }

    @Override
    public void swingForAttack(InteractionHand hand) {
        this.events.add("swing");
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
    public LivingEntity getControllingPassenger() {
        return null;
    }

    @Override
    public Entity getFirstPassenger() {
        return null;
    }

    @Override
    public Entity getControlledVehicle() {
        return null;
    }

    @Override
    public PathNavigation getNavigation() {
        return this.navigation;
    }
}
