((dx,dy,scroll,activate) => {
  const key = Symbol.for('orbit.gamepad.cursor');
  let cursor = document[key];
  if (!cursor || !cursor.dot?.isConnected) {
    const dot = document.createElement('div');
    dot.setAttribute('aria-hidden','true');
    dot.style.cssText = 'position:fixed!important;pointer-events:none!important;z-index:2147483647!important;width:15px!important;height:15px!important;background:#fff!important;border:3px solid #147ed2!important;border-radius:100%!important;box-shadow:0 0 0 1px #000,0 2px 7px #000!important;transform:translate(-50%,-50%)!important';
    document.documentElement.append(dot);
    cursor = document[key] = { dot, x:innerWidth/2, y:innerHeight/2 };
    addEventListener('mousemove',()=>{dot.style.opacity='0';},{passive:true});
  }
  const {dot}=cursor;
  cursor.x=Math.max(3,Math.min(innerWidth-4,cursor.x+dx));
  cursor.y=Math.max(3,Math.min(innerHeight-4,cursor.y+dy));
  dot.style.left=cursor.x+'px';
  dot.style.top=cursor.y+'px';
  dot.style.opacity='1';
  const target=document.elementFromPoint(cursor.x,cursor.y);
  if (scroll || (dy>0 && cursor.y>=innerHeight-4) || (dy<0 && cursor.y<=3)) {
    let p=target;
    while (p && p!==document.body && !(p.scrollHeight>p.clientHeight && /auto|scroll/.test(getComputedStyle(p).overflowY))) p=p.parentElement;
    (p && p!==document.body ? p : window).scrollBy(0,scroll||dy);
  }
  if (activate && target) {
    const control=target.closest('a,button,input,select,textarea,label,summary,[role="button"],[role="link"]') || target;
    if (control instanceof HTMLAnchorElement && control.target==='_blank' && control.protocol==='https:' && !control.hasAttribute('download')) {
      location.assign(control.href);
    } else {
      control.focus?.({preventScroll:true});
      control.click?.();
    }
  }
})
