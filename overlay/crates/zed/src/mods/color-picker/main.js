import { View, canvas, div, h_flex, v_flex } from "gpui-kit";
import { commands, openOverlay, closeOverlay, props } from "jeg";
import { clamp, format, hex, hsv, rgb, scan } from "./colors.js";

const H = 156, W = 272;
const button = (id, title, action, bg) => div().id(id).px(10).py(5).rounded(4)
  .bg(bg).hover_bg("#42699b").cursor_pointer().child(title).on_click(action);

export default class ColorPicker extends View {
  init(input, cx) {
    if (input?.match) {
      this.target = input;
      this.state = hsv(input.match.color);
    } else if (input?.editorBackground && !cx.checking) {
      this.background = true;
      cx.task(ctx => this.refresh(ctx));
    }
  }

  onCommand({command, args}, cx) {
    if (!this.background) return;
    if (command === "editor.changed") {
      // A focus click can announce the same active item before its click
      // reaches us. Keep that item's hit table until its revision changes.
      if (args.reason === "active" && args.editor === this.active?.editor) return;
      if (args.reason === "closed" && args.editor !== this.active?.editor) return;
      if (args.reason === "active" || args.reason === "closed") this.active = null;
      this.refresh(cx);
    } else if (command === "editor.swatch") {
      const {editor, version, index, offset, x, y} = args;
      const match = this.active?.matches[index];
      if (editor === this.active?.editor && version === this.active.version && match?.start === offset) {
        openOverlay({kind:"popup", frame:"none", at:[x,y+10],
          props:{editor,version,match,readOnly:this.active.readOnly}}).catch(() => {});
      }
    }
  }

  // Host commands can only be issued in a live callback. Wait for an
  // outstanding result in a short-lived job, then stop until the next event.
  receive(cx, request, done) {
    let result;
    request.then(value => { result = value; });
    const check = ctx => {
      if (result) done(result, ctx);
      else ctx.after(16, check);
    };
    cx.after(16, check);
  }

  refresh(cx) {
    if (this.busy) { this.again = true; return; }
    this.busy = true;
    const finish = ctx => {
      this.busy = false;
      if (this.again) {
        this.again = false;
        this.refresh(ctx);
      }
    };
    this.receive(cx, commands.call("editor.visible"), (result, ctx) => {
      if (!result.ok) { this.active = null; return finish(ctx); }
      const {editor, version, start, text, readOnly} = result.value;
      const key = [editor, version, start, text.length, readOnly].join(":");
      if (key === this.active?.key) return finish(ctx);
      const matches = scan(text, start);
      const swatches = matches.map(m => ({offset:m.start,end:m.end,color:hex(m.color)}));
      this.receive(ctx, commands.call("editor.decorate", {editor,version,swatches}), (reply, next) => {
        this.active = reply.ok ? {editor,version,key,matches,readOnly} : null;
        finish(next);
      });
    });
  }

  dismiss() {
    return closeOverlay(props().overlay).catch(() => {});
  }

  save(cx) {
    if (this.saving || this.target.readOnly) return;
    const {editor,version,match} = this.target;
    const text = format(match.raw,this.state);
    this.saving = true;
    this.receive(cx, commands.call("editor.replace", {editor,version,start:match.start,end:match.end,text}), (result, ctx) => {
      if (result.ok) this.dismiss();
      else { this.error = "Could not apply. Reopen the swatch."; ctx.notify(); }
    });
  }

  control(id, drawing, width, set) {
    const update = (x,y,cx) => {
      set(clamp(x/width),clamp(y/H));
      cx.notify();
    };
    return drawing.id(id).w(width).h(H).cursor_pointer()
      .on("mouse_down", (event,cx) => {
        this.origin = [event.x-event.localX, event.y-event.localY];
        update(event.localX,event.localY,cx);
      })
      .onDrag((event,cx) => {
        if (this.origin) update(event.x-this.origin[0],event.y-this.origin[1],cx);
      });
  }

  render() {
    if (!this.target) return div().w(0).h(0);
    const [h,s,v,a] = this.state;
    const plane = canvas(W,H), hue = canvas(20,H), alpha = canvas(20,H);
    // Two native gradients keep the worker cost independent of the plane size.
    plane.gradient(0,0,W,H,90,"#ffffff",hex(rgb(h,1,1)))
      .gradient(0,0,W,H,180,"#00000000","#000000ff");
    for (let i=0; i<6; i++) {
      hue.gradient(0,i*H/6,20,H/6,180,hex(rgb(i*60,1,1)),hex(rgb((i+1)*60,1,1)));
    }
    alpha.rect(0,0,20,H,"#bbbbbb");
    for (let y=0; y<H; y+=10) {
      alpha.rect(y%20 ? 10 : 0,y,10,Math.min(10,H-y),"#777777");
    }
    alpha.gradient(0,0,20,H,180,hex(rgb(h,s,v)),hex(rgb(h,s,v,0)));
    const ring = (x,y,r) => plane.dot(x,y,r,"#10141b").dot(x,y,r-1,"#ffffff")
      .dot(x,y,r-3,hex(rgb(h,s,v)));
    ring(s*W,(1-v)*H,6);
    for (const [bar,f] of [[alpha,1-a],[hue,h/360]]) {
      const y = Math.max(2,Math.min(H-2,f*H));
      bar.rect(0,y-2,20,4,"#111111").rect(0,y-1,20,2,"#ffffff");
    }
    return v_flex().w(352).p(12).gap(10).bg("#151920").text_color("#ecf0f6").text_size(13)
      .child(h_flex().gap(8)
        .child(div().w(22).h(22).rounded(4).bg(hex(rgb(...this.state))).border(1).border_color("#8793a6"))
        .child(div().font_mono().child(format(this.target.match.raw,this.state))))
      .child(h_flex().gap(8)
        .child(this.control("sv",plane,W,(x,y)=>{this.state[1]=x; this.state[2]=1-y;}))
        .child(this.control("alpha",alpha,20,(_,y)=>{this.state[3]=1-y;}))
        .child(this.control("hue",hue,20,(_,y)=>{this.state[0]=360*y;})))
      .child(h_flex().gap(6)
        .child(div().flex_1().text_color("#adb9cb").child(this.error || "Opacity  "+Math.round(a*100)+"%"))
        .child(button("cancel","Cancel",()=>this.dismiss(),"#292f39"))
        .child(button("apply",this.target.readOnly ? "Read only" : "Apply",(_,cx)=>this.save(cx),this.target.readOnly ? "#292f39" : "#275daf")));
  }
}
