package dev.jeg.mobile;

import android.graphics.*;
import android.text.TextUtils;
import android.view.*;
import android.widget.*;
import java.io.File;
import java.util.*;

/** Project shortcuts and terminal working directories are starting points. */
final class Browser {
    private final Workbench host;
    private final Remote connection;
    private final Runnable previous;
    private final String terminalDirectory;
    private final Deque<String> history=new ArrayDeque<>();

    Browser(Workbench host,Remote connection,String terminalDirectory) {
        previous=host.returnPage();
        this.host=host; this.connection=connection; this.terminalDirectory=terminalDirectory;
    }

    void start() {
        if (terminalDirectory!=null) visit(terminalDirectory);
        else host.async("Cannot load locations",()->{
            List<String> shortcuts=connection.places().shortcuts();
            return ()->{ if(shortcuts.isEmpty()) places(); else visit(shortcuts.get(0)); };
        });
    }

    private void visit(String path) {
        if(!path.equals(history.peek())) history.push(path);
        show();
    }

    private void places() {
        new FolderPicker(host,connection,history.isEmpty()?terminalDirectory:history.peek(),false,this::visit).show();
    }

    private void openFile(String path) {
        String name=new File(path).getName();
        host.message("Opening "+name+"…");
        host.async("Cannot open "+name,()->{
            Remote.Document doc=connection.open(path);
            return ()->new SourceEditor(host,connection,history.element(),this::show,path,doc);
        });
    }

    private static final FileKind[] KINDS=FileKind.values();

    private int dp(int n) { return host.dp(n); }

    private TextView text(String value,int size,String role,boolean bold) {
        TextView v=new TextView(host);
        v.setText(value);
        host.style(p->v.setTextColor(p.get(role)));
        v.setTextSize(size);
        if(bold) v.setTypeface(Typeface.create("sans-serif-medium",Typeface.NORMAL));
        v.setSingleLine();
        v.setEllipsize(TextUtils.TruncateAt.MIDDLE);
        return v;
    }

    private ImageButton tool(int drawable,String title,Runnable action) {
        ImageButton b=new ImageButton(host);
        b.setImageResource(drawable);
        b.setContentDescription(title);
        b.setTooltipText(title);
        host.style(p->{
            b.setColorFilter(p.get("foreground"));
            host.touch(b,Color.TRANSPARENT,p.get("accent"));
        });
        b.setMinimumWidth(dp(48));
        b.setOnClickListener(v->action.run());
        return b;
    }

    private void goTo(String dir) {
        EditText path=host.field("Absolute path",dir);
        path.setSelection(path.length());
        var dialog=host.dialog().setTitle("Go to folder").setView(path)
                .setNegativeButton("Cancel",null).setPositiveButton("Go",null).show();
        Runnable go=()->{
            String value=path.getText().toString();
            if(!value.startsWith("/") || value.indexOf(0)>=0) {
                path.setError("Enter an absolute directory path");
                return;
            }
            dialog.dismiss();
            visit(new File(value).toPath().normalize().toString());
        };
        dialog.getButton(android.app.Dialog.BUTTON_POSITIVE).setOnClickListener(v->go.run());
        path.setOnEditorActionListener((v,a,e)->{go.run();return true;});
        path.requestFocus();
        dialog.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE);
    }

    private void show() {
        String dir=history.element();
        LinearLayout body=host.open(Workbench.Screen.FILES,"File Explorer",()->{
            history.pop();
            if(history.isEmpty()) previous.run(); else show();
        });
        Runnable shell=()->host.openShell(connection,dir);
        host.commands.add("Files: Show places","locations project home",this::places);
        host.commands.navigate("Files: Refresh folder","reload directory",this::show);
        host.commands.add("Files: Go to folder","absolute path directory",()->goTo(dir));
        host.commands.navigate("Terminal: New shell here","create open terminal folder jegd",shell);
        LinearLayout bar=host.header;
        bar.setPadding(dp(2),dp(4),dp(4),dp(2));
        bar.addView(tool(R.drawable.back,"Back",host::onBackPressed));
        host.fill(bar,text("File Explorer",20,"foreground",true));
        bar.addView(tool(R.drawable.retry,"Refresh folder",this::show));
        bar.addView(tool(R.drawable.terminal,"New terminal here",shell));

        ListView list=new ListView(host);
        list.setDivider(null);
        list.setItemsCanFocus(true);
        host.fill(body,list);
        LinearLayout top=host.column();
        list.addHeaderView(top,null,false);
        LinearLayout hero=host.column();
        host.style(p->hero.setBackgroundColor(p.get("chrome")));
        int gutter=dp(16);
        hero.setPadding(gutter,0,gutter,dp(12));
        top.addView(hero);
        LinearLayout overview=host.row();
        overview.setGravity(Gravity.CENTER_VERTICAL);
        overview.setPadding(0,dp(4),0,dp(4));
        hero.addView(overview,-1,-2);
        LinearLayout title=host.column();
        title.setPaddingRelative(0,0,dp(12),0);
        host.fill(overview,title);
        title.addView(text(host.hostName,12,"muted",false));
        String name=new File(dir).getName();
        TextView folder=text(name.isEmpty()?"Filesystem":name,22,"foreground",true);
        folder.setPadding(0,dp(2),0,dp(2));
        title.addView(folder);
        title.addView(text(dir,13,"accent",false));
        overview.setContentDescription("Go to folder. Current path "+dir);
        overview.setFocusable(true);
        overview.setOnClickListener(v->goTo(dir));
        int[] counts=new int[KINDS.length];
        FrameLayout chart=new FrameLayout(host);
        View ring=new View(host) {
            final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
            @Override protected void onDraw(Canvas canvas) {
                float inset=dp(4),angle=-90;
                paint.setStyle(Paint.Style.STROKE);
                paint.setStrokeWidth(dp(7));
                paint.setColor(host.appearance.active.get("border"));
                canvas.drawCircle(getWidth()/2f,getHeight()/2f,getWidth()/2f-inset,paint);
                for(int i=1;i<counts.length;i++) {
                    if(counts[i]==0) continue;
                    float arc=360f*counts[i]/counts[0];
                    paint.setColor(color(KINDS[i]));
                    canvas.drawArc(inset,inset,getWidth()-inset,getHeight()-inset,
                            angle,arc==360?arc:Math.max(arc*.8f,arc-3),false,paint);
                    angle+=arc;
                }
            }
        };
        host.style(p->ring.invalidate());
        chart.addView(ring,-1,-1);
        TextView total=text("…",14,"foreground",true);
        total.setSingleLine(false);
        total.setAutoSizeTextTypeUniformWithConfiguration(10,14,1,android.util.TypedValue.COMPLEX_UNIT_SP);
        total.setPadding(dp(10),dp(6),dp(10),dp(6));
        total.setGravity(Gravity.CENTER);
        chart.addView(total,-1,-1);
        overview.addView(chart,dp(76),dp(76));
        LinearLayout nav=host.row();
        nav.setPadding(0,dp(8),0,0);
        hero.addView(nav);
        String parent=new File(dir).getParent();
        if(parent!=null) {
            host.commands.navigate("Files: Parent folder","directory up",()->visit(parent));
            host.fill(nav,action("↑ Parent",()->visit(parent)));
            nav.addView(new Space(host),dp(8),1);
        }
        host.fill(nav,action("Go to",()->goTo(dir)));
        nav.addView(new Space(host),dp(8),1);
        host.fill(nav,action("Places",this::places));
        // Keep navigation available even if listing this directory fails.
        list.setAdapter(new ArrayAdapter<String>(host,android.R.layout.simple_list_item_1));
        host.message("Loading files…");
        host.async("Cannot list "+dir,()->{
            List<String> entries=connection.list(dir);
            int[] totals=new int[KINDS.length];
            List<Entry> files=new ArrayList<>();
            for(String entry:entries) {
                FileKind kind=FileKind.of(entry);
                totals[kind.ordinal()]++;
                files.add(new Entry(entry,kind));
            }
            totals[0]=files.size();
            return ()->{
                host.message("");
                System.arraycopy(totals,0,counts,0,counts.length);
                ring.invalidate();
                total.setText(files.size()+"\n"+(files.size()==1?"item":"items"));
                overview.setContentDescription("Go to folder. Current path "+dir+", "+files.size()+" items");
                populate(list,top,dir,files,counts);
            };
        });
    }

    private TextView action(String label,Runnable click) {
        TextView v=text(label,14,"accent",true);
        v.setGravity(Gravity.CENTER);
        v.setPadding(dp(4),0,dp(4),0);
        v.setFocusable(true);
        host.style(p->host.touch(v,p.get("raised"),p.get("accent")));
        v.setOnClickListener(view->click.run());
        return v;
    }

    private record Entry(String name,FileKind kind) {}

    private int color(FileKind kind) {
        var palette=host.appearance.active;
        return palette.colors.getOrDefault(kind.role,palette.get("accent"));
    }

    private void icon(ImageView view,FileKind kind) {
        view.setImageResource(switch(kind) {
            case ALL -> R.drawable.stack;
            case FOLDERS -> R.drawable.folder;
            case CODE -> R.drawable.mobile_code;
            case DOCS -> R.drawable.document;
            case IMAGES -> R.drawable.photo;
            case AUDIO -> R.drawable.audio_file;
            case VIDEO -> R.drawable.run_view;
            case OTHER -> R.drawable.sessions;
        });
        int tint=color(kind);
        view.setColorFilter(tint);
        view.setBackground(host.surface(Color.argb(28,Color.red(tint),Color.green(tint),Color.blue(tint)),12));
        int pad=dp(6);
        view.setPadding(pad,pad,pad,pad);
    }

    private void styleTile(View tile) {
        var p=host.appearance.active;
        host.touch(tile,tile.isSelected()?p.get("selected"):Color.TRANSPARENT,p.get("accent"));
    }

    private void populate(ListView list,LinearLayout top,String dir,List<Entry> files,int[] counts) {
        LinearLayout panel=host.column();
        host.style(p->panel.setBackground(host.surface(p.get("surface"),18)));
        int gutter=dp(16);
        panel.setPadding(dp(8),dp(12),dp(8),dp(8));
        LinearLayout.LayoutParams margin=new LinearLayout.LayoutParams(-1,-2);
        margin.setMargins(dp(8),dp(10),dp(8),0);
        top.addView(panel,margin);
        TextView heading=text("Categories",17,"foreground",true);
        heading.setPadding(0,0,0,dp(6));
        panel.addView(heading);
        TextView summary=text("",17,"foreground",true);
        summary.setPadding(gutter,dp(14),gutter,dp(8));
        top.addView(summary);
        LinearLayout[] tiles=new LinearLayout[KINDS.length];
        ArrayList<Entry> visible=new ArrayList<>();
        BaseAdapter adapter=new BaseAdapter() {
            public int getCount() { return visible.size(); }
            public Entry getItem(int i) { return visible.get(i); }
            public long getItemId(int i) { return i; }
            public View getView(int i,View recycled,ViewGroup parent) {
                LinearLayout row=(LinearLayout)recycled;
                if(row==null) {
                    row=host.row();
                    row.setPadding(gutter,dp(7),gutter,dp(7));
                    row.setMinimumHeight(dp(48));
                    row.setGravity(Gravity.CENTER_VERTICAL);
                    row.addView(new ImageView(host),dp(34),dp(34));
                    TextView title=new TextView(host);
                    title.setTextSize(15);
                    title.setSingleLine();
                    title.setEllipsize(TextUtils.TruncateAt.MIDDLE);
                    title.setPadding(dp(12),0,dp(6),0);
                    host.fill(row,title);
                    ImageView arrow=new ImageView(host);
                    arrow.setImageResource(R.drawable.chevron);
                    arrow.setRotation(90);
                    row.addView(arrow,dp(18),dp(18));
                }
                var palette=host.appearance.active;
                row.setBackgroundColor(palette.get("surface"));
                ((TextView)row.getChildAt(1)).setTextColor(palette.get("foreground"));
                ((ImageView)row.getChildAt(2)).setColorFilter(palette.get("muted"));
                Entry item=getItem(i);
                boolean folder=item.kind()==FileKind.FOLDERS;
                icon((ImageView)row.getChildAt(0),item.kind());
                String name=item.name();
                ((TextView)row.getChildAt(1)).setText(folder?name.substring(0,name.length()-1):name);
                row.getChildAt(2).setVisibility(folder?View.VISIBLE:View.INVISIBLE);
                row.setContentDescription((folder?"Folder ":"File ")+name);
                return row;
            }
        };
        list.setAdapter(adapter);
        host.style(p->adapter.notifyDataSetChanged());
        list.setDrawSelectorOnTop(true);
        list.setOnItemClickListener((parent,v,position,id)->{
            Entry item=(Entry)parent.getItemAtPosition(position);
            if(item==null) return;
            String path=new File(dir,item.name()).getPath();
            if(item.kind()==FileKind.FOLDERS) visit(path); else openFile(path);
        });
        java.util.function.Consumer<FileKind> filter=kind->{
            visible.clear();
            for(Entry item:files) if(kind==FileKind.ALL || kind==item.kind()) visible.add(item);
            for(int i=0;i<tiles.length;i++) {
                boolean selected=KINDS[i]==kind;
                tiles[i].setSelected(selected);
                styleTile(tiles[i]);
            }
            String title=kind==FileKind.ALL?"Contents":kind.label;
            summary.setText(files.isEmpty()?"Empty folder":title+"  ·  "+visible.size());
            adapter.notifyDataSetChanged();
        };
        LinearLayout line=null;
        for(FileKind kind:KINDS) {
            if(kind.ordinal()%4==0) {
                line=host.row();
                panel.addView(line,-1,-2);
            }
            LinearLayout tile=host.column();
            tiles[kind.ordinal()]=tile;
            tile.setGravity(Gravity.CENTER);
            tile.setPadding(dp(2),dp(6),dp(2),dp(6));
            ImageView symbol=new ImageView(host);
            host.style(p->{
                icon(symbol,kind);
                styleTile(tile);
            });
            tile.addView(symbol,dp(34),dp(34));
            TextView label=text(kind.label,12,"foreground",true);
            label.setGravity(Gravity.CENTER);
            label.setPadding(0,dp(3),0,0);
            tile.addView(label,-1,-2);
            TextView count=text(String.valueOf(counts[kind.ordinal()]),12,"muted",false);
            count.setGravity(Gravity.CENTER);
            tile.addView(count,-1,-2);
            tile.setContentDescription(kind.label+", "+counts[kind.ordinal()]+" items");
            tile.setFocusable(true);
            tile.setOnClickListener(v->filter.accept(kind));
            host.fill(line,tile);
        }
        filter.accept(FileKind.ALL);
        list.setSelection(0);
    }
}
