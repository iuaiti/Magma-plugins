import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.entity.player.Abilities;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.scores.PlayerTeam;

final class Watcher extends ServerPlayer {
    boolean spectator;
    boolean creative;
    boolean alive;
    boolean swimming;
    boolean inWater;
    boolean hero;
    boolean discrete;
    double visibility;
    ItemStack main;
    ItemStack off;
    Entity seat;

    Watcher() {
        super(null, null, null, null);
    }

    static Watcher create(MobShell.Shell level, int id) {
        Watcher watcher = MobShell.allocate(Watcher.class);
        MobShell.set(watcher, Entity.class, "level", level);
        MobShell.set(watcher, Entity.class, "id", id);
        MobShell.set(watcher, Entity.class, "eyeHeight", 1.62F);
        MobShell.set(watcher, Entity.class, "dimensions", EntityDimensions.scalable(0.6F, 1.8F));
        watcher.alive = true;
        watcher.visibility = 1.0;
        watcher.main = ItemStack.EMPTY;
        watcher.off = ItemStack.EMPTY;
        watcher.moved(Vec3.ZERO);
        MobShell.set(watcher, Player.class, "abilities", new Abilities());
        MobShell.set(watcher, Entity.class, "type", EntityTypes.PLAYER);
        level.players.add(watcher);
        return watcher;
    }

    void moveTo(double x, double y, double z) {
        MobShell.place(this, x, y, z, 0.6F, 1.8F);
    }

    void moved(Vec3 speed) {
        MobShell.set(this, Entity.class, "lastKnownSpeed", speed);
    }

    @Override
    public boolean isPassenger() {
        return this.seat != null;
    }

    @Override
    public Entity getVehicle() {
        return this.seat;
    }

    @Override
    public boolean isDiscrete() {
        return this.discrete;
    }

    @Override
    public boolean isSleeping() {
        return false;
    }

    @Override
    public boolean isSpectator() {
        return this.spectator;
    }

    @Override
    public boolean isInWater() {
        return this.inWater;
    }

    @Override
    public boolean isInLiquid() {
        return this.isInWater() || this.isInLava();
    }

    @Override
    public boolean isSwimming() {
        return this.swimming;
    }

    @Override
    public boolean addEffect(MobEffectInstance effect, Entity source) {
        ((MobShell.Shell) this.level()).record("grace " + this.getId() + " " + effect.getDuration() + " " + source.getId());
        return true;
    }

    @Override
    public boolean hasEffect(net.minecraft.core.Holder<net.minecraft.world.effect.MobEffect> effect) {
        return this.hero && effect == net.minecraft.world.effect.MobEffects.HERO_OF_THE_VILLAGE;
    }

    @Override
    public boolean isCreative() {
        return this.creative;
    }

    @Override
    public PlayerTeam getTeam() {
        return null;
    }

    @Override
    public boolean isAlive() {
        return this.alive;
    }

    @Override
    public double getVisibilityPercent(ServerLevel level, Entity targeting) {
        return this.visibility;
    }

    @Override
    public ItemStack getMainHandItem() {
        return this.main;
    }

    @Override
    public ItemStack getOffhandItem() {
        return this.off;
    }

    @Override
    public ItemStack getItemBySlot(EquipmentSlot slot) {
        return switch (slot) {
            case MAINHAND -> this.main;
            case OFFHAND -> this.off;
            default -> ItemStack.EMPTY;
        };
    }
}
