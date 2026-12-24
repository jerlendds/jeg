package dev.jeg.mobile;

/** Coordinates are relative to the visible workbench, above the keyboard. */
final class CommandSwipe {
    private float x,y,distance,slop;
    private boolean tracking,claimed;

    void start(float x,float y,int width,int height,float density,int slop) {
        this.x=x;
        this.y=y;
        this.slop=slop;
        claimed=false;
        tracking=y>=height-Math.min(88*density,height*.4f) && Math.abs(x-width/2f)<=width*.25f;
        distance=Math.min(68*density,height*.3f);
    }

    boolean tracking() { return tracking; }
    boolean claimed() { return claimed; }

    // Once a child has received CANCEL it must never receive the rest of this swipe.
    void cancel() { tracking=false; }

    boolean move(float currentX,float currentY) {
        if(!tracking) return false;
        float up=y-currentY,side=Math.abs(currentX-x);
        if(up < -slop || (side>2*slop && side>up)) {
            cancel();
            return false;
        }
        if(up>slop && up>side*1.25f) claimed=true;
        return claimed && up>=distance && up>side*1.25f;
    }
}
