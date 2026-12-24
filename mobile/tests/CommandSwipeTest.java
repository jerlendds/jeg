package dev.jeg.mobile;

public final class CommandSwipeTest {
    public static void main(String[] args) {
        CommandSwipe swipe=new CommandSwipe();
        for(int density=1;density<=4;density++) {
            int width=360*density,height=800*density,x=width/2,y=height-64*density;
            swipe.start(x,y,width,height,density,8*density);
            assert !swipe.move(x,y-20*density);
            assert swipe.claimed();
            assert swipe.move(x+16*density,y-82*density);
            swipe.cancel();
            assert !swipe.move(x,y-200*density);
            assert swipe.claimed();

            swipe.start(x,y,width,height,density,8*density);
            assert !swipe.move(x+50*density,y-8*density);
            assert !swipe.move(x,y-130*density);
            assert !swipe.claimed();

            swipe.start(x,height/2,width,height,density,8*density);
            assert !swipe.move(x,0);
            swipe.start(x,20*density,width,height,density,8*density);
            assert !swipe.move(x,height);
            swipe.start(x,height-25*density,width,height,density,8*density);
            assert swipe.move(x,height-105*density);
        }
    }
}
