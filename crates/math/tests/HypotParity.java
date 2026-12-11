import java.io.BufferedWriter;
import java.io.IOException;
import java.io.OutputStreamWriter;
import java.util.SplittableRandom;

public class HypotParity {
    public static void main(String[] args) throws IOException {
        BufferedWriter out = new BufferedWriter(new OutputStreamWriter(System.out), 1 << 16);
        SplittableRandom random = new SplittableRandom(54321L);
        int count = Integer.parseInt(args[0]);
        double[] special = {0.0, -0.0, 1.0, -1.0, 3.0, 4.0, Double.MIN_VALUE, Double.MIN_NORMAL, Double.MAX_VALUE, Double.POSITIVE_INFINITY, Double.NEGATIVE_INFINITY, Double.NaN, 0x1p500, 0x1p-500, 0x1p60};
        for (double x : special) {
            for (double y : special) {
                line(out, x, y);
            }
        }
        for (int i = 0; i < count; i++) {
            double x;
            double y;
            switch (i % 5) {
                case 0 -> {
                    x = (float) (random.nextDouble() * 2.0 - 1.0);
                    y = (float) (random.nextDouble() * 2.0 - 1.0);
                }
                case 1 -> {
                    x = (float) ((random.nextDouble() * 2.0 - 1.0) * Math.pow(2.0, random.nextInt(-30, 30)));
                    y = (float) ((random.nextDouble() * 2.0 - 1.0) * Math.pow(2.0, random.nextInt(-30, 30)));
                }
                case 2 -> {
                    x = random.nextDouble() * 2.0 - 1.0;
                    y = x * (1.0 + (random.nextDouble() - 0.5) * 1.0E-3);
                }
                case 3 -> {
                    double scale = Math.pow(2.0, random.nextInt(-1074, 1023));
                    x = (random.nextDouble() * 2.0 - 1.0) * scale;
                    y = (random.nextDouble() * 2.0 - 1.0) * Math.pow(2.0, random.nextInt(-1074, 1023));
                }
                default -> {
                    x = Double.longBitsToDouble(random.nextLong());
                    y = Double.longBitsToDouble(random.nextLong());
                }
            }
            line(out, x, y);
        }
        out.flush();
    }

    private static void line(BufferedWriter out, double x, double y) throws IOException {
        out.write("hypot " + Double.doubleToRawLongBits(x) + " " + Double.doubleToRawLongBits(y) + "=" + Double.doubleToLongBits(Math.hypot(x, y)));
        out.newLine();
    }
}
