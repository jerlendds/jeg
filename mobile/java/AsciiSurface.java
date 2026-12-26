package dev.jeg.mobile;

/** Sample a 200 x 200 alpha mask. Only the glyphs carry color. */
final class AsciiSurface {
    interface Glyph {
        void draw(int x,int y,char symbol,int opacity);
    }

    private static boolean inside(int[] mask,int x,int y) {
        return x>=0 && y>=0 && x<200 && y<200 && (mask[y*200+x]>>>24)>=128;
    }

    private static boolean edge(int[] mask,int x,int y,int radius) {
        return !inside(mask,x-radius,y) || !inside(mask,x+radius,y)
            || !inside(mask,x,y-radius) || !inside(mask,x,y+radius);
    }

    static void render(int[] mask,boolean compact,Glyph output) {
        int step=compact?4:2;
        for(int y=step;y<200;y+=step*3/2) {
            for(int x=step/2;x<200;x+=step) {
                if(!inside(mask,x,y)) continue;
                boolean rim=edge(mask,x,y,step);
                boolean near=rim || edge(mask,x,y,step*3);
                // Stable grain keeps edges still while the face moves.
                int seed=(x*73856093)^(y*19349663);
                int noise=(seed^(seed>>>13))&255;
                double wave=Math.sin(.087*y+.9*Math.sin(.068*x));
                int light=rim?235:near?140:compact?103:55;
                int opacity=Math.min(255,light+(int)(wave*24)+noise/6);
                if(!near && noise<(compact?20:55)) continue;
                String ramp=rim?"=+*#%@:":near?"-:+*=.":"..:,-+";
                output.draw(x,y,ramp.charAt(noise%ramp.length()),opacity);
            }
        }
    }
}
