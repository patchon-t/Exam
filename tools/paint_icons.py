# Builds the FLUENT icon map for the mockup: Fluent UI System Icons (Regular),
# with Excel-style colour painted onto selected icons.
import re,json
import sys
# Usage:
#   python3 tools/paint_icons.py <icons-dir> > fluent.js          (for docs/mockup.html)
#   python3 tools/paint_icons.py <icons-dir> --gtk <out-dir>      (SVG files for the GTK app)
#   <icons-dir> = the icons/ folder of the npm package @fluentui/svg-icons (MIT, by Microsoft)
D=sys.argv[1].rstrip('/')+'/'
GTK_OUT=sys.argv[3] if len(sys.argv)>3 and sys.argv[2]=='--gtk' else None
# Our command name -> Fluent icon name
M=dict(save='save',undo='arrow_undo',redo='arrow_redo',search='search',paste='clipboard_paste',cut='cut',copy='copy',painter='paint_brush',
grow='font_increase',shrink='font_decrease',bold='text_bold',italic='text_italic',underline='text_underline',dunder='text_underline_double',strike='text_strikethrough',
border='border_all',fill='paint_bucket',fontcolor='text_color',vtop='align_top',vmid='align_center_vertical',vbot='align_bottom',al='text_align_left',ac='text_align_center',ar='text_align_right',
inddec='text_indent_decrease',indinc='text_indent_increase',orient='text_direction_rotate_270_right',wrap='text_wrap',merge='table_cells_merge',pct='text_percent',
decinc='decimal_arrow_right',decdec='decimal_arrow_left',cond='table_lightning',table='table_simple',styles='paint_brush_sparkle',ins='table_insert_row',del_='table_delete_row',fmt='table_edit',
sum='autosum',filldown='arrow_down',clear='eraser',sortfilter='arrow_sort',sort='text_sort_ascending',sortza='text_sort_descending',filter='filter',find='search',
pic='image',shapes='shapes',colchart='data_bar_vertical',linechart='data_line',pie='data_pie',recchart='chart_multiple',link='link',textbox='textbox',hf='document_header_footer',
eq='math_formula',sym='math_symbols',comment='comment',newcomment='comment_add',comments='comment_multiple',star='star',recent='history',money='money_calculator',logic='braces',textf='text_t',
clock='calendar_clock',lookup='table_search',math='math_symbols',names='tag',namesmulti='tag_multiple',calc='arrow_clockwise',options='settings',trace='arrow_routing',
getdata='database',csv='document_table',web='globe',fromtable='table_arrow_up',refresh='arrow_sync',t2c='text_column_two',dedupe='table_dismiss',valid='table_simple_checkmark',flash='flash',
group='group',ungroup='group_dismiss',margins='document_margins',orientp='orientation',size='page_fit',printarea='print',theme='color',spell='text_proofing_tools',thes='book_open',
lock='lock_closed',protectwb='shield_lock',share='share',normal='grid',pagebreak='document_page_break',pagelay='document_one_page',zoom='zoom_in',zsel='zoom_fit',newwin='window_new',
freeze='table_freeze_column_and_row',split='split_vertical',hide='eye_off',unhide='eye',chevron='chevron_up',home='home',open='folder_open',print='print',export='arrow_export',back='arrow_left',
info='info',newdoc='document_add',saveas='save_edit',help='question_circle',feedback='person_feedback',whatsnew='sparkle',keyboard='keyboard',guide='book_question_mark',
delete='delete',dropdown='chevron_down',close='dismiss',enter='checkmark',chevron_left='chevron_left',chevron_right='chevron_right',minus='subtract',prev='arrow_previous',next='arrow_next',add='add',receipt='receipt',todo='task_list_ltr',calendar='calendar',budget='money')
def path(n,v='regular'):
    s=open(f'{D}{n}_24_{v}.svg').read()
    return re.search(r'<svg[^>]*>(.*)</svg>',s,re.S).group(1)
def dstr(n,v='regular'):
    return re.search(r' d="([^"]+)"',path(n,v)).group(1)

# Office-like flat palette
BLUE='#2B7CD3'; BLUE_L='#A9CDF2'; GREEN='#21A366'; GREEN_L='#9FDDB8'; RED='#D83B3B'; RED_L='#F5ABAB'
AMBER='#F2B233'; AMBER_L='#FBD98A'; YELLOW='#FFC83D'; ORANGE='#E97B26'; ORANGE_L='#F7BE8F'; PINK='#F59AB5'; BROWN='#C98A4B'

def tint(n,c): return f'<path fill="{c}" d="{dstr(n,"filled")}"/>'
def reg(n,c=None): return f'<path{" fill=%r"%c if c else ""} d="{dstr(n)}"/>'.replace("'",'"')
def under(markup): return markup
def badge(kind,c):
    k={'add':'add_circle','x':'dismiss_circle','ok':'checkmark_circle'}
    if kind=='edit':
        return ('<circle cx="18" cy="18" r="6.6" fill="var(--ribbon)"/>'
                f'<path fill="{c}" transform="translate(12 12) scale(.5)" d="{dstr("edit","filled")}"/>')
    return ('<circle cx="18" cy="18" r="6.6" fill="var(--ribbon)"/>'
            f'<path fill="{c}" transform="translate(12 12) scale(.5)" d="{dstr(k[kind],"filled")}"/>')
def split_last(n):  # split off the last absolute-M subpath (a separate shape)
    d=dstr(n); i=d.rindex('M'); return d[:i],d[i:]
# table_simple cell rectangles (2 x 2)
TS={'tl':(4.5,4.5),'tr':(12.75,4.5),'bl':(4.5,12.75),'br':(12.75,12.75)}
def cells(**k): return ''.join(f'<rect x="{TS[p][0]}" y="{TS[p][1]}" width="6.75" height="6.75" fill="{c}"/>' for p,c in k.items())
TL3=[4.5,10,15.5]
def cell3(cx,cy,c): return f'<rect x="{TL3[cx]}" y="{TL3[cy]}" width="4" height="4" fill="{c}"/>'
TABLE=reg('table_simple')

cond_body,cond_bolt=split_last('table_lightning')
P={
 # Home
 'paste':'<rect x="3.8" y="4.8" width="14" height="15.8" rx="1.6" fill="%s"/><rect x="10.9" y="8.7" width="9.4" height="12.6" rx=".8" fill="#fff"/>'%BROWN+reg('clipboard_paste'),
 'painter':f'<rect x="6.2" y="2.9" width="11.8" height="8.4" fill="{YELLOW}"/>'+reg('paint_brush'),
 'cond':cell3(1,0,RED_L)+cell3(0,1,BLUE_L)+cell3(1,1,RED_L)+f'<path d="{cond_body}"/><path fill="{AMBER}" d="{cond_bolt}"/>',
 'table':cells(tl=BLUE,tr=BLUE,bl=BLUE_L,br=BLUE_L)+TABLE,
 'styles':cells(tl=BLUE_L,tr=AMBER_L,bl=GREEN_L,br=RED_L)+TABLE,
 'ins':TABLE+badge('add',GREEN),
 'del':TABLE+badge('x',RED),
 'fmt':TABLE+badge('edit',BLUE),
 'filldown':reg('arrow_down',BLUE),
 'clear':tint('eraser',PINK)+reg('eraser'),
 'sortfilter':reg('arrow_sort',BLUE),
 # Insert
 'pic':tint('image',BLUE_L)+reg('image'),
 'shapes':tint('shapes',ORANGE_L)+reg('shapes'),
 'colchart':tint('data_bar_vertical',BLUE)+reg('data_bar_vertical'),
 'linechart':reg('data_line',BLUE),
 'pie':tint('data_pie',ORANGE)+reg('data_pie'),
 'recchart':tint('chart_multiple',BLUE_L)+reg('chart_multiple'),
 # Page Layout
 'theme':tint('color',AMBER_L)+reg('color'),
 # Formulas
 'recent':reg('history',BLUE),
 'star':tint('star',YELLOW)+reg('star'),
 'money':tint('money_calculator',GREEN_L)+reg('money_calculator'),
 'clock':tint('calendar_clock',BLUE_L)+reg('calendar_clock'),
 'names':tint('tag',AMBER_L)+reg('tag'),
 'namesmulti':tint('tag_multiple',AMBER_L)+reg('tag_multiple'),
 'trace':reg('arrow_routing',BLUE),
 # Data
 'web':tint('globe',BLUE_L)+reg('globe'),
 'refresh':reg('arrow_sync',GREEN),
 'valid':TABLE+badge('ok',GREEN),
 'flash':tint('flash',YELLOW)+reg('flash'),
 # Review
 'lock':tint('lock_closed',AMBER)+reg('lock_closed'),
 'protectwb':tint('shield_lock',AMBER_L)+reg('shield_lock'),
 # Help
 'help':reg('question_circle',BLUE),
 'whatsnew':tint('sparkle',YELLOW)+reg('sparkle'),
}
out={k.rstrip('_'):path(n) for k,n in M.items()}
for k,v in P.items(): out[k]=v
PAINTED=sorted(P)
if GTK_OUT:
    import os,glob
    os.makedirs(GTK_OUT,exist_ok=True)
    for f in glob.glob(GTK_OUT+'/exam-*.svg'): os.remove(f)
    head='<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">'
    for k,v in out.items():
        if k in P:
            # Painted icons keep their colours, so they are not symbolic.
            # One file per theme: the outline and the badge cut-out colour differ.
            for theme,ink,bg in (('light','#424242','#ffffff'),('dark','#d6d6d6','#2a2e34')):
                body=re.sub(r'<path d=',f'<path fill="{ink}" d=',v).replace('var(--ribbon)',bg)
                open(f'{GTK_OUT}/exam-{k}-{theme}.svg','w').write(head+body+'</svg>\n')
        else:
            # Plain icons are symbolic: GTK recolours them to the text colour.
            open(f'{GTK_OUT}/exam-{k}-symbolic.svg','w').write(head+v+'</svg>\n')
    sys.exit(0)
print('const FLUENT='+json.dumps(out,separators=(',',':'))+';')
print('const PAINTED='+json.dumps(PAINTED)+';')
