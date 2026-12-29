package id.tinydroid.suite;

import id.tinydroid.suite.tetangga.Sebelah;
import java.lang.reflect.*;
import java.util.*;

/** Methods and fields get their records when somebody asks for them the first time (core/src/class.rs): what comes out must not depend on who asks when. */
public class Tabel {
    static void eq(Object a, Object b) { Suite.eq(a, b); }

    public static class Dasar {
        int own() { return 1; }
        protected int shared() { return 10; }
        public int both() { return own() * 100 + shared(); }
        public final int inherited(int x) { return x + 1; }
    }
    /** In the same package again */
    static class Anak extends Dasar { int own() { return 3; } }
    static class Cucu extends Anak { protected int shared() { return 30; } long wide(long a, int b, double c) { return a * b + (long) c; } }

    static class Lambat { int work(int x) { return x * 3 + 1; } int quiet() { return 5; } int loop(int n) { int s = 0; for (int i = 0; i < n; i++) s = s * 31 + work(i); return s; } int ask() { return quiet(); } }
    /** Is loaded long after the code of the one above was translated */
    static class Datang extends Lambat { @Override int work(int x) { return x ^ 5; } @Override int quiet() { return 6; } }

    /** Fields of all sizes, so that there are holes, and somebody who fills them */
    static class Isi { byte a = 1; long b = 2; Object c = "tiga"; short d = 4; }
    static class Penuh extends Isi { boolean e = true; double f = 6.5; char g = 'g'; String h = "h"; int i = 9; byte j = 10; float k = 11.5f; static long L = 1L << 40; static byte M = 13; static String N = "n"; static final double O = 15.25; static int P = 16; short c = 17; }

    interface Tetap { int SATU = 1; String DUA = "dua"; long TIGA = 3; }
    static class Punya implements Tetap { static final int EMPAT = 4; static String LIMA = "lima"; }
    interface Banyak { int a(int x); String b(String s, long l); void c() throws java.io.IOException; default int d() { return a(20) + 1; } }

    static int naive(int n) { int s = 0; for (int i = 0; i < n; i++) s = s * 31 + (i * 3 + 1); return s; }
    static int xor(int n) { int s = 0; for (int i = 0; i < n; i++) s = s * 31 + (i ^ 5); return s; }
    static Object read(Object o, Class<?> c, String n) throws Exception { Field f = c.getDeclaredField(n); f.setAccessible(true); return f.get(o); }
    static String names(Member[] l) { TreeSet<String> s = new TreeSet<>(); for (Member m : l) if (!m.isSynthetic()) s.add(m.getName()); return s.toString(); }

    static int scramble(int x) {
        x ^= x << 13; x ^= x >>> 17; x ^= x << 5;
        x ^= x << 13; x ^= x >>> 17; x ^= x << 5;
        x ^= x << 13; x ^= x >>> 17; x ^= x << 5;
        x ^= x << 13; x ^= x >>> 17; x ^= x << 5;
        x ^= x << 13; x ^= x >>> 17; x ^= x << 5;
        x ^= x << 13; x ^= x >>> 17; x ^= x << 5;
        return x;
    }

    static void all(Suite s) {
        s.test("who overrides whom", () -> {
            eq(new Dasar().both(), 110); eq(new Sebelah().both(), 120); eq(new Sebelah().own(), 2); eq(new Anak().both(), 310); eq(new Cucu().both(), 330); eq(((Dasar) new Cucu()).own(), 3);
            Method m = Dasar.class.getDeclaredMethod("own"); eq(m.invoke(new Sebelah()), 1); eq(m.invoke(new Cucu()), 3);
        });
        s.test("integer leaf method", () -> {
            int x = 12345;
            for (int i = 0; i < 50000; i++) x = scramble(x);
            eq(x, -879797424); // 300000 xorshift32 steps from 12345
        });
        s.test("a class comes late", () -> {
            Lambat a = new Lambat(); int want = naive(1000); for (int i = 0; i < 300; i++) eq(a.loop(1000), want);
            Lambat b = (Lambat) Class.forName("id.tinydroid.suite.Tabel$Datang").getDeclaredConstructor().newInstance();
            for (int i = 0; i < 50; i++) { eq(b.loop(1000), xor(1000)); eq(a.loop(1000), want); }
            // nobody had asked for this one before
            eq(b.ask(), 6); eq(a.ask(), 5);
        });
        s.test("only its own methods", () -> {
            // the file has a number for `inherited` of this class, too, because it is called like that here
            Cucu c = new Cucu(); eq(c.inherited(4), 5); eq(c.wide(1L << 33, 3, 7.9), (3L << 33) + 7);
            eq(names(Cucu.class.getDeclaredMethods()), "[shared, wide]"); eq(names(Dasar.class.getDeclaredMethods()), "[both, inherited, own, shared]");
            try { Cucu.class.getDeclaredMethod("inherited", int.class); eq(1, 2); } catch (NoSuchMethodException e) { }
            eq(Cucu.class.getMethod("inherited", int.class).getDeclaringClass(), Dasar.class); eq(Modifier.toString(Dasar.class.getDeclaredMethod("inherited", int.class).getModifiers()), "public final");
        });
        s.test("fields of all sizes", () -> {
            Penuh p = new Penuh(); p.k = 1.25f; p.j = -3; ((Isi) p).c = "lain"; p.a = 100;
            eq(p.a + " " + p.b + " " + ((Isi) p).c + " " + p.d + " " + p.e + " " + p.f + " " + p.g + " " + p.h + " " + p.i + " " + p.j + " " + p.k + " " + p.c, "100 2 lain 4 true 6.5 g h 9 -3 1.25 17");
            eq(read(p, Isi.class, "c"), "lain"); eq(read(p, Penuh.class, "c"), (short) 17); eq(read(p, Penuh.class, "f"), 6.5); eq(read(p, Isi.class, "d"), (short) 4); eq(read(p, Penuh.class, "j"), (byte) -3);
            eq(read(null, Penuh.class, "L"), 1L << 40); eq(read(null, Penuh.class, "M"), (byte) 13); eq(read(null, Penuh.class, "N"), "n"); eq(read(null, Penuh.class, "O"), 15.25); Penuh.P++; eq(read(null, Penuh.class, "P"), 17);
            eq(names(Penuh.class.getDeclaredFields()), "[L, M, N, O, P, c, e, f, g, h, i, j, k]"); eq(Modifier.toString(Penuh.class.getDeclaredField("O").getModifiers()), "static final");
            // no two of them lie in the same place
            for (Class<?> c : new Class<?>[] { Isi.class, Penuh.class }) for (Field f : c.getDeclaredFields()) if (!Modifier.isStatic(f.getModifiers()) && f.getType() == byte.class) { f.setAccessible(true); Object[] was = every(p); f.setByte(p, (byte) 77); Object[] is = every(p); int n = 0; for (int i = 0; i < is.length; i++) if (!is[i].equals(was[i])) n++; eq(n, 1); }
        });
        s.test("constants from above", () -> {
            eq(Punya.class.getField("DUA").get(null), "dua"); eq(Punya.class.getField("TIGA").getLong(null), 3L); eq(read(null, Punya.class, "EMPAT"), 4); eq(read(null, Punya.class, "LIMA"), "lima"); eq(Punya.class.getFields().length, 3);
        });
        s.test("a proxy knows its methods", () -> {
            StringBuilder log = new StringBuilder();
            Banyak b = (Banyak) Proxy.newProxyInstance(Tabel.class.getClassLoader(), new Class<?>[] { Banyak.class }, (o, m, a) -> { log.append(m.getName()).append(a == null ? 0 : a.length); switch (m.getName()) { case "a": return (Integer) a[0] * 2; case "b": return a[0] + "" + a[1]; case "c": throw new java.io.IOException("dari c"); case "d": return 7; default: return null; } });
            eq(b.a(4), 8); eq(b.b("x", 5L), "x5"); eq(b.d(), 7); try { b.c(); eq(1, 2); } catch (java.io.IOException e) { eq(e.getMessage(), "dari c"); } eq(log.toString(), "a1b2d0c0");
        });
    }
    static Object[] every(Penuh p) { return new Object[] { p.a, p.b, ((Isi) p).c, p.d, p.e, p.f, p.g, p.h, p.i, p.j, p.k, p.c }; }
}
