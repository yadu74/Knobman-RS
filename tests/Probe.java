import java.lang.reflect.*;
import java.net.*;
import java.io.*;

/** Headless oracle: runs original JKnobMan jar code without the Swing GUI.
 *  Usage: java -cp . Probe <jar> <mode> [args...]
 *  modes:
 *    hilight <src.png> <out.png> <sdir> <sden> <edir> <offset> <eden>
 *    layer <knobfile> <layerIndex> <out.png> <framesTotal>
 */
public class Probe {
    static URLClassLoader cl;
    static Object unsafe;
    static Method alloc;

    static Class<?> c(String n) throws Exception { return Class.forName(n, true, cl); }

    static Object newInstance(String n) throws Exception {
        return alloc.invoke(unsafe, c(n));
    }

    static Field f(Object o, String name) throws Exception {
        Class<?> k = o.getClass();
        while (k != null) {
            try {
                Field fl = k.getDeclaredField(name);
                fl.setAccessible(true);
                return fl;
            } catch (NoSuchFieldException e) { k = k.getSuperclass(); }
        }
        throw new NoSuchFieldException(name);
    }
    static void set(Object o, String name, Object v) throws Exception { f(o, name).set(o, v); }
    static Object get(Object o, String name) throws Exception { return f(o, name).get(o); }

    static Object ctor(String n, Class<?>[] types, Object... args) throws Exception {
        Constructor<?> ct = c(n).getDeclaredConstructor(types);
        ct.setAccessible(true);
        return ct.newInstance(args);
    }

    static Object param(String cls, Object val) throws Exception {
        Class<?> k = c(cls);
        if (cls.equals("ParamV")) return k.getConstructor(double.class).newInstance(((Number) val).doubleValue());
        if (cls.equals("ParamS")) return k.getConstructor(int.class).newInstance(((Number) val).intValue());
        if (cls.equals("ParamI")) return k.getConstructor(int.class).newInstance(((Number) val).intValue());
        if (cls.equals("ParamC")) {
            Constructor<?> ct = k.getDeclaredConstructor(int.class);
            ct.setAccessible(true);
            return ct.newInstance(((Number) val).intValue());
        }
        if (cls.equals("ParamT")) return k.getConstructor(String.class).newInstance(val);
        throw new IllegalArgumentException(cls);
    }

    public static void main(String[] a) throws Exception {
        cl = new URLClassLoader(new URL[]{ new File(a[0]).toURI().toURL() }, Probe.class.getClassLoader());
        Class<?> uc = Class.forName("sun.misc.Unsafe");
        Field uf = uc.getDeclaredField("theUnsafe");
        uf.setAccessible(true);
        unsafe = uf.get(null);
        alloc = uc.getMethod("allocateInstance", Class.class);

        if (a[1].equals("metrics")) {
            // metrics <fontname> <size> <string>
            java.awt.Font f = new java.awt.Font(a[2], java.awt.Font.PLAIN, Integer.parseInt(a[3]));
            java.awt.image.BufferedImage bi = new java.awt.image.BufferedImage(8, 8, java.awt.image.BufferedImage.TYPE_INT_ARGB);
            java.awt.Graphics2D g = bi.createGraphics();
            java.awt.FontMetrics fm = g.getFontMetrics(f);
            System.out.println("ascent=" + fm.getAscent() + " descent=" + fm.getDescent() + " leading=" + fm.getLeading()
                + " space=" + fm.charWidth(' ') + " width=" + fm.stringWidth(a[4]) + " height=" + fm.getHeight());
            return;
        }
        if (a[1].equals("hilight")) {
            Object bmp = ctor("Bitmap", new Class[]{String.class}, a[2]);
            Object eff = newInstance("Eff");
            Object prefs = newInstance("Prefs");
            set(prefs, "width", get(bmp, "width"));
            set(prefs, "height", get(bmp, "height"));
            set(eff, "prefs", prefs);
            Method m = c("Eff").getMethod("Hilight", c("Bitmap"), double.class, double.class, double.class, double.class, double.class);
            m.invoke(eff, bmp, Double.parseDouble(a[4]), Double.parseDouble(a[5]), Double.parseDouble(a[6]), Double.parseDouble(a[7]), Double.parseDouble(a[8]));
            c("Bitmap").getMethod("Write", String.class, String.class).invoke(bmp, a[3], "png");
            System.out.println("ok");
        } else if (a[1].equals("layer")) {
            Object prefs = mkPrefs(a[2], Integer.parseInt(a[5]));
            Object ctl = mkCtl(prefs);
            Object ppr = ctor("ProfileReader", new Class[]{String.class}, a[2]);
            int w = (Integer) get(prefs, "width"), h = (Integer) get(prefs, "height");
            Object dest = ctor("Bitmap", new Class[]{int.class, int.class}, w, h);
            renderLayer(ppr, Integer.parseInt(a[3]), prefs, ctl, dest, true, Integer.parseInt(a[5]));
            c("Bitmap").getMethod("Write", String.class, String.class).invoke(dest, a[4], "png");
            System.out.println("ok");
        } else if (a[1].equals("frame")) {
            // frame <knob> <out> <total>
            Object prefs = mkPrefs(a[2], Integer.parseInt(a[4]));
            Object ctl = mkCtl(prefs);
            Object ppr = ctor("ProfileReader", new Class[]{String.class}, a[2]);
            c("ProfileReader").getMethod("SetSection", String.class).invoke(ppr, "Prefs");
            int nl = ri(ppr, "Layers", 1);
            int w = (Integer) get(prefs, "width"), h = (Integer) get(prefs, "height");
            Object dest = ctor("Bitmap", new Class[]{int.class, int.class}, w, h);
            boolean[] vis = new boolean[nl];
            boolean anySolo = false;
            for (int i = 0; i < nl; i++) {
                c("ProfileReader").getMethod("SetSection", String.class).invoke(ppr, "Layer" + (i + 1));
                boolean solo = ri(ppr, "VisibleSolo", 0) != 0;
                anySolo |= solo;
                int v = ri(ppr, "Visible1_" + i, -1);
                c("ProfileReader").getMethod("SetSection", String.class).invoke(ppr, "Prefs");
                v = ri(ppr, "Visible1_" + i, -1);
                c("ProfileReader").getMethod("SetSection", String.class).invoke(ppr, "Layer" + (i + 1));
                boolean visible = v >= 0 ? v != 0 : ri(ppr, "Visible", 1) != 0;
                vis[i] = anySoloPlaceholder(solo, visible);
            }
            boolean[] soloArr = new boolean[nl];
            for (int i = 0; i < nl; i++) {
                c("ProfileReader").getMethod("SetSection", String.class).invoke(ppr, "Layer" + (i + 1));
                soloArr[i] = ri(ppr, "VisibleSolo", 0) != 0;
            }
            for (int i = 0; i < nl; i++) {
                boolean show = anySolo ? soloArr[i] : vis[i];
                if (!show) continue;
                renderLayer(ppr, i, prefs, ctl, dest, true, Integer.parseInt(a[4]));
            }
            c("Bitmap").getMethod("Write", String.class, String.class).invoke(dest, a[3], "png");
            System.out.println("ok");
        }
    }

    static boolean anySoloPlaceholder(boolean solo, boolean visible) { return solo || visible; }

    static Object mkPrefs(String knob, int total) throws Exception {
        Object ppr = ctor("ProfileReader", new Class[]{String.class}, knob);
        c("ProfileReader").getMethod("SetSection", String.class).invoke(ppr, "Prefs");
        Object prefs = newInstance("Prefs");
        int ow = ri(ppr, "OutputSizeX", 32);
        int oh = ri(ppr, "OutputSizeY", 32);
        int os = ri(ppr, "OverSampling", 0);
        set(prefs, "width", ow << os);
        set(prefs, "height", oh << os);
        set(prefs, "frames", total + 1);
        return prefs;
    }

    static Object mkCtl(Object prefs) throws Exception {
        Object ctl = newInstance("Control");
        set(ctl, "prefs", prefs);
        Object curves = Array.newInstance(c("AnimCurve"), 8);
        for (int i = 0; i < 8; i++) Array.set(curves, i, ctor("AnimCurve", new Class[]{}));
        set(ctl, "animcurve", curves);
        // headless singletons for Text / Shape primitives
        Field cf = c("Control").getDeclaredField("inst");
        cf.setAccessible(true);
        cf.set(null, ctl);
        Object ge = newInstance("GUIEditor");
        set(ge, "fonts", new String[]{"SansSerif", "Serif", "Monospaced", "Dialog"});
        Field gf = c("GUIEditor").getDeclaredField("inst");
        gf.setAccessible(true);
        gf.set(null, ge);
        return ctl;
    }

    static void renderLayer(Object ppr, int li, Object prefs, Object ctl, Object dest, boolean add, int total) throws Exception {
        c("ProfileReader").getMethod("SetSection", String.class).invoke(ppr, "Layer" + (li + 1));
            Object prim = newInstance("Primitive");
            set(prim, "prefs", prefs);
            Object eff = newInstance("Eff");
            set(eff, "prefs", prefs);
            set(eff, "ctl", ctl);

            // primitive params
            String[] primNames = {"None","Image","Circle","CircleFill","MetalCircle","WaveCircle","Sphere","Rect","RectFill","Triangle","Line","RadiateLine","H-Lines","V-Lines","Text","Shape"};
            String pn = (String) c("ProfileReader").getMethod("ReadString", String.class, String.class).invoke(ppr, "Primitive", "None");
            int ty = 0;
            for (int i = 0; i < primNames.length; i++) if (primNames[i].equals(pn)) ty = i;
            set(prim, "type", param("ParamS", ty));
            Object col = ctor("Col", new Class[]{int.class, int.class, int.class},
                ri(ppr, "ColR", 255), ri(ppr, "ColG", 0), ri(ppr, "ColB", 0));
            Object pcol = ctor("ParamCol", new Class[]{c("Col")}, col);
            set(prim, "color", pcol);
            String[][] vf = {
                {"aspect","PrimAspect","0"},{"round","PrimRound","0"},{"width","PrimWidth","10"},{"length","PrimLength","50"},
                {"step","PrimStep","20"},{"anglestep","PrimAngleStep","45"},{"emboss","PrimEmboss","0"},{"embossdiffuse","PrimEmbossDiffuse","0"},
                {"ambient","PrimAmbient","50"},{"lightdir","PrimLightDir","-50"},{"specular","PrimSpecular","0"},{"specularwidth","PrimSpecWidth","50"},
                {"texturedepth","PrimTexture","0"},{"texturezoom","PrimTexZoom","100"},{"diffuse","PrimDiffuse","0"},{"fontsize","PrimSize","50"},
            };
            for (String[] v : vf) set(prim, v[0], param("ParamV", rf(ppr, v[1], Double.parseDouble(v[2]))));
            String[][] ci = {{"bold","PrimBold","0"},{"italic","PrimItalic","0"},{"textalign","PrimTextAlign","0"},{"transparent","Transparent","0"},{"autofit","AutoFit","1"},{"intellialpha","IntelliAlpha","0"},{"numframe","PrimFrames","1"},{"framealign","PrimAlign","0"},{"fill","PrimFill","1"}};
            for (String[] v : ci) {
                String cls = v[0].equals("autofit") || v[0].equals("bold") || v[0].equals("italic") || v[0].equals("fill") ? "ParamC" : (v[0].equals("intellialpha") || v[0].equals("numframe") ? "ParamI" : "ParamS");
                set(prim, v[0], param(cls, ri(ppr, v[1], Integer.parseInt(v[2]))));
            }
            set(prim, "texturefile", param("ParamS", 0));
            set(prim, "texturename", rs(ppr, "PrimTextureFile", ""));
            set(prim, "file", param("ParamT", rs(ppr, "PrimFile", "")));
            set(prim, "text", param("ParamT", rs(ppr, "PrimText", "")));
            set(prim, "shape", param("ParamT", rs(ppr, "PrimShape", "")));
            set(prim, "font", param("ParamS", 0));
            // texture embedded
            byte[] tx = (byte[]) c("ProfileReader").getMethod("ExtractFile", String.class).invoke(ppr, "TexBmp");
            if (tx.length > 0) {
                Object tbmp = ctor("Bitmap", new Class[]{byte[].class}, tx);
                Object tex = ctor("Tex", new Class[]{c("Bitmap"), String.class}, tbmp, rs(ppr, "PrimTextureFile", ""));
                set(prim, "tex", tex);
            }
            // shared image: earlier layer with same PrimFile (Control.LoadLayer)
            String curFile = rs(ppr, "PrimFile", "");
            if (!curFile.isEmpty()) {
                for (int ii = 0; ii < li; ii++) {
                    c("ProfileReader").getMethod("SetSection", String.class).invoke(ppr, "Layer" + (ii + 1));
                    String f2 = rs(ppr, "PrimFile", "");
                    if (f2.equals(curFile)) {
                        byte[] im2 = (byte[]) c("ProfileReader").getMethod("ExtractFile", String.class).invoke(ppr, "ImgBmp");
                        if (im2.length > 0) {
                            set(prim, "bmpImage", ctor("Bitmap", new Class[]{byte[].class}, im2));
                            break;
                        }
                    }
                }
                c("ProfileReader").getMethod("SetSection", String.class).invoke(ppr, "Layer" + (li + 1));
            }
            byte[] im = (byte[]) c("ProfileReader").getMethod("ExtractFile", String.class).invoke(ppr, "ImgBmp");
            if (im.length > 0) {
                set(prim, "bmpImage", ctor("Bitmap", new Class[]{byte[].class}, im));
            }
            int w = (Integer) get(prefs, "width"), h = (Integer) get(prefs, "height");
            set(prim, "bmp", ctor("Bitmap", new Class[]{int.class, int.class}, w, h));

            // eff params
            String[][] ev = {
                {"zoomxf","Zoom1","100"},{"zoomxt","Zoom2","100"},{"zoomyf","ZoomY1","100"},{"zoomyt","ZoomY2","100"},
                {"offxf","LayerOffsetX1","0"},{"offxt","LayerOffsetX2","0"},{"offyf","LayerOffsetY1","0"},{"offyt","LayerOffsetY2","0"},
                {"centerx","RotCenterX1","0"},{"centery","RotCenterY1","0"},{"anglef","Angle1","0"},{"anglet","Angle2","0"},
                {"alphaf","Alpha1","100"},{"alphat","Alpha2","100"},{"brightf","Brightness1","0"},{"brightt","Brightness2","0"},
                {"contrastf","Contrast1","0"},{"contrastt","Contrast2","0"},{"saturationf","Saturation1","0"},{"saturationt","Saturation2","0"},
                {"huef","Hue1","0"},{"huet","Hue2","0"},{"mask1grad","MaskGradation","0"},{"mask1startf","MaskStart1","-140"},{"mask1startt","MaskStart2","-140"},
                {"mask1stopf","MaskStop1","140"},{"mask1stopt","MaskStop2","140"},{"mask2grad","Mask2Gradation","0"},{"mask2startf","Mask2Start1","-140"},
                {"mask2startt","Mask2Start2","-140"},{"mask2stopf","Mask2Stop1","140"},{"mask2stopt","Mask2Stop2","140"},
                {"fmaskstart","FMaskStart","0"},{"fmaskstop","FMaskStop","0"},{"slightdirf","LightDir","-45"},{"slightdirt","LightDir2","-45"},
                {"sdensityf","Lighting","0"},{"sdensityt","Lighting2","0"},{"dlightdirf","LightDirD","-45"},{"dlightdirt","LightDirD2","-45"},
                {"doffsetf","ShadowOffset1","5"},{"doffsett","ShadowOffset2","5"},{"ddensityf","ShadowDensity1","0"},{"ddensityt","ShadowDensity2","0"},
                {"ddiffusef","ShadowDiffuse1","0"},{"ddiffuset","ShadowDiffuse2","0"},{"dsgrad","ShadowGradate","100"},
                {"ilightdirf","LightDirI","-45"},{"ilightdirt","LightDirI2","-45"},{"ioffsetf","IShadowOffset1","5"},{"ioffsett","IShadowOffset2","5"},
                {"idensityf","IShadowDensity1","0"},{"idensityt","IShadowDensity2","0"},{"idiffusef","IShadowDiffuse1","20"},{"idiffuset","IShadowDiffuse2","20"},
                {"elightdirf","LightDirE","-45"},{"elightdirt","LightDirE2","-45"},{"eoffsetf","HilightOffset1","0"},{"eoffsett","HilightOffset2","0"},
                {"edensityf","HilightDensity1","0"},{"edensityt","HilightDensity2","0"},
            };
            for (String[] v : ev) set(eff, v[0], param("ParamV", rf(ppr, v[1], Double.parseDouble(v[2]))));
            String[][] ec = {
                {"antialias","Antialias","1"},{"unfold","Unfold","0"},{"zoomxysepa","ZoomXYSepa","0"},{"keepdir","KeepDir","0"},
                {"mask1ena","UseMask","0"},{"mask2ena","UseMask2","0"},{"dlightdirena","LightDirDEn","0"},{"ilightdirena","LightDirIEn","0"},{"elightdirena","LightDirEEn","0"},
            };
            for (String[] v : ec) set(eff, v[0], param("ParamC", ri(ppr, v[1], Integer.parseInt(v[2]))));
            String[][] es = {
                {"zoomxanim","AnimateZoom","ZoomCurve"},{"zoomyanim","AnimateZoomY","ZoomYCurve"},{"offxanim","AnimateLayerOffsetX","LayerOffsetXCurve"},
                {"offyanim","AnimateLayerOffsetY","LayerOffsetYCurve"},{"angleanim","AnimateAngle","AngleCurve"},{"alphaanim","AnimateAlpha","AlphaCurve"},
                {"brightanim","AnimateBrightness","BrightnessCurve"},{"contrastanim","AnimateContrast","ContrastCurve"},{"saturationanim","AnimateSaturation","SaturationCurve"},
                {"hueanim","AnimateHue","HueCurve"},{"mask1startanim","AnimateMaskStart","MaskStartCurve"},{"mask1stopanim","AnimateMaskStop","MaskStopCurve"},
                {"mask2startanim","AnimateMask2Start","Mask2StartCurve"},{"mask2stopanim","AnimateMask2Stop","Mask2StopCurve"},
                {"slightdiranim","AnimateLightDir","LightDirCurve"},{"sdensityanim","AnimateLighting","LightingCurve"},
                {"dlightdiranim","AnimateLightDirD","LightDirDCurve"},{"doffsetanim","AnimateShadowOffset","ShadowOffsetCurve"},
                {"ddensityanim","AnimateShadowDensity","ShadowDensityCurve"},{"ddiffuseanim","AnimateShadowDiffuse","ShadowDiffuseCurve"},
                {"ilightdiranim","AnimateLightDirI","LightDirICurve"},{"ioffsetanim","AnimateIShadowOffset","IShadowOffsetCurve"},
                {"idensityanim","AnimateIShadowDensity","IShadowDensityCurve"},{"idiffuseanim","AnimateIShadowDiffuse","IShadowDiffuseCurve"},
                {"elightdiranim","AnimateLightDirE","LightDirECurve"},{"eoffsetanim","AnimateHilightOffset","HilightOffsetCurve"},
                {"edensityanim","AnimateHilightDensity","HilightDensityCurve"},
            };
            for (String[] v : es) {
                int an = ri(ppr, v[1], 0);
                int cv = an == 0 ? 0 : ri(ppr, v[2], 1) + 1;
                set(eff, v[0], param("ParamS", cv));
            }
            String[][] ei = {{"animstep","AnimStep","0"},{"mask1type","MaskType","0"},{"mask1graddir","MaskGradDir","0"},{"mask2op","Mask2Operation","0"},{"mask2type","Mask2Type","0"},{"mask2graddir","Mask2GradDir","0"},{"fmaskena","UseFMask","0"},{"dstype","ShadowType","0"}};
            for (String[] v : ei) {
                String cls = v[0].equals("animstep") ? "ParamI" : "ParamS";
                set(eff, v[0], param(cls, ri(ppr, v[1], Integer.parseInt(v[2]))));
            }
            set(eff, "fmaskbits", param("ParamT", rs(ppr, "FMaskBits", "")));

        // --- Layer.RenderFrame equivalent (frame 0) ---
        int frame = 0;
        int fmaskena = paramValI(eff, "fmaskena");
        if (fmaskena == 1) {
            double f = total > 0 ? (frame * 100.0) / total : 0.0;
            if (f < paramValD(eff, "fmaskstart") || f > paramValD(eff, "fmaskstop")) return;
        }
        if (fmaskena == 2) {
            String bits = (String) get(paramObj(eff, "fmaskbits"), "val");
            int l = bits.length();
            if (l > 0 && total > 0) {
                int p = (int) ((double) frame / total * l);
                if (p >= l) p = l - 1;
                if (p >= 0 && bits.charAt(p) == '0') return;
            }
        }
        boolean unfold = paramValI(eff, "unfold") != 0;
        int animstep = paramValI(eff, "animstep");
        int totalFrame, startFrame, endFrame;
        if (unfold) {
            if (animstep == 0) { totalFrame = total + 1; startFrame = 0; endFrame = total; }
            else { totalFrame = animstep; startFrame = 0; endFrame = animstep - 1; }
        } else if (animstep == 0) { totalFrame = total + 1; startFrame = endFrame = frame; }
        else if (total > 0) { totalFrame = animstep; startFrame = endFrame = frame * (animstep - 1) / total; }
        else { totalFrame = animstep; startFrame = endFrame = 0; }
        boolean anim = primCheckAnim(prim);
        if (!anim) c("Primitive").getMethod("Render", int.class, int.class).invoke(prim, 0, 2);
        Method apply = c("Eff").getMethod("Apply", c("Bitmap"), c("Bitmap"), boolean.class, c("Col"), int.class, int.class, int.class, int.class, double.class);
        for (int fr = startFrame; fr <= endFrame; fr++) {
            if (anim) c("Primitive").getMethod("Render", int.class, int.class).invoke(prim, fr, totalFrame);
            double r = totalFrame <= 1 ? 0.0 : (double) fr / (totalFrame - 1);
            apply.invoke(eff, get(prim, "bmp"), dest, add, col, 0, 0, w, h, r);
        }
    }

    static Object paramObj(Object o, String name) throws Exception { return get(o, name); }
    static int paramValI(Object o, String name) throws Exception { return (Integer) get(get(o, name), "val"); }
    static double paramValD(Object o, String name) throws Exception { return (Double) get(get(o, name), "val"); }
    static boolean primCheckAnim(Object prim) throws Exception {
        int ty = paramValI(prim, "type");
        if (ty == 1 && paramValI(prim, "numframe") > 1) return true;
        return ty == 14;
    }

    static int ri(Object ppr, String k, int d) throws Exception {
        return (Integer) c("ProfileReader").getMethod("ReadInt", String.class, int.class).invoke(ppr, k, d);
    }
    static double rf(Object ppr, String k, double d) throws Exception {
        return (Double) c("ProfileReader").getMethod("ReadFloat", String.class, float.class).invoke(ppr, k, (float) d);
    }
    static String rs(Object ppr, String k, String d) throws Exception {
        return (String) c("ProfileReader").getMethod("ReadString", String.class, String.class).invoke(ppr, k, d);
    }
}
