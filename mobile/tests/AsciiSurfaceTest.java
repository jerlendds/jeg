package dev.jeg.mobile;

public class AsciiSurfaceTest {
    public static void main(String[] args) {
        int[] mask=new int[200*200];
        for(int y=20;y<180;y++) for(int x=20;x<180;x++)
            if(x<80 || x>=120 || y<80 || y>=120) mask[y*200+x]=-1;
        for(boolean compact:new boolean[]{true,false}) {
            int[] emitted=new int[mask.length];
            AsciiSurface.render(mask,compact,(x,y,symbol,opacity)->{
                assert mask[y*200+x]!=0;
                assert symbol>=33 && symbol<=126;
                assert opacity>0 && opacity<=255;
                emitted[y*200+x]=opacity;
            });
            int rim=0,inside=0;
            for(int y=40;y<160;y++) for(int x=20;x<60;x++) {
                int alpha=emitted[y*200+x];
                if(x<22+ (compact?1:0)) rim=Math.max(rim,alpha);
                if(x>=40) inside=Math.max(inside,alpha);
            }
            assert rim>inside && inside>0;
        }
    }
}
