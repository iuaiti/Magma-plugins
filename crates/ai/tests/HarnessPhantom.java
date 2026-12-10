import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.tags.TagKey;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.Mob;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.control.JumpControl;
import net.minecraft.world.entity.ai.control.LookControl;
import net.minecraft.world.entity.ai.control.MoveControl;
import net.minecraft.world.entity.ai.goal.GoalSelector;
import net.minecraft.world.entity.ai.navigation.PathNavigation;
import net.minecraft.world.entity.animal.feline.Cat;
import net.minecraft.world.entity.monster.Phantom;
import net.minecraft.world.level.material.Fluid;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.scores.PlayerTeam;

final class HarnessPhantom extends Phantom implements MobShell.Recorded {
    static final float WIDTH = 0.9F;
    static final float HEIGHT = 0.5F;
    static final String OWNER = "net.minecraft.world.entity.monster.Phantom$";
    RandomSource random;
    MobShell.Navigation navigation;
    List<String> events;
    boolean hurtRecently;

    HarnessPhantom() {
        super(null, null);
    }

    static final class Hisser extends Cat {
        boolean alive;

        Hisser() {
            super(null, null);
        }

        static Hisser create() {
            return MobShell.allocate(Hisser.class);
        }

        void moveTo(double x, double y, double z) {
            MobShell.place(this, x, y, z, 0.6F, 0.7F);
        }

        @Override
        public boolean isAlive() {
            return this.alive;
        }

        @Override
        public void hiss() {
        }
    }

    static HarnessPhantom create(MobShell.Shell level, long seed, int id, RandomSource script) {
        HarnessPhantom mob = MobShell.allocate(HarnessPhantom.class);
        MobShell.body(mob, level, id);
        MobShell.set(mob, Entity.class, "type", EntityTypes.PHANTOM);
        MobShell.set(mob, Entity.class, "dimensions", EntityDimensions.scalable(WIDTH, HEIGHT));
        MobShell.set(mob, Entity.class, "eyeHeight", 0.175F);
        MobShell.set(mob, Entity.class, "deltaMovement", Vec3.ZERO);
        mob.random = RandomSource.create(seed);
        MobShell.set(mob, Entity.class, "random", mob.random);
        mob.events = new ArrayList<>();
        mob.navigation = MobShell.navigation(level, mob, mob.events);
        mob.navigation.script = script;
        mob.clearHome();
        MobShell.set(mob, Phantom.class, "moveTargetPoint", Vec3.ZERO);
        try {
            MobShell.set(mob, Phantom.class, "attackPhase", Class.forName(OWNER + "AttackPhase").getEnumConstants()[0]);
            Constructor<?> move = Class.forName(OWNER + "PhantomMoveControl").getDeclaredConstructor(Phantom.class, Mob.class);
            move.setAccessible(true);
            mob.moveControl = (MoveControl<?>) move.newInstance(mob, mob);
            Constructor<?> look = Class.forName(OWNER + "PhantomLookControl").getDeclaredConstructor(Mob.class);
            look.setAccessible(true);
            mob.lookControl = (LookControl) look.newInstance(mob);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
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

    Object field(String name) {
        try {
            Field field = Phantom.class.getDeclaredField(name);
            field.setAccessible(true);
            return field.get(this);
        } catch (ReflectiveOperationException error) {
            throw new IllegalStateException(error);
        }
    }

    String phase() {
        return this.field("attackPhase").toString();
    }

    String anchor() {
        BlockPos anchor = (BlockPos) this.field("anchorPoint");
        return anchor == null ? "none" : anchor.getX() + " " + anchor.getY() + " " + anchor.getZ();
    }

    Vec3 moveTarget() {
        return (Vec3) this.field("moveTargetPoint");
    }

    GoalSelector goals() {
        return this.goalSelector;
    }

    GoalSelector targets() {
        return this.targetSelector;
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
        return 0.7;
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
    public boolean wasHurtRecently() {
        return this.hurtRecently;
    }

    @Override
    public void playSound(SoundEvent sound, float volume, float pitch) {
        this.events.add("swoop " + Float.floatToRawIntBits(pitch));
    }

    @Override
    public boolean doHurtTarget(ServerLevel level, Entity target) {
        this.events.add("hurt " + target.getId());
        return true;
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
