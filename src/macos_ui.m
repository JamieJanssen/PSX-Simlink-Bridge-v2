// AppKit and UserDefaults are accessed only on the macOS main thread.
#import <AppKit/AppKit.h>
#import <Foundation/Foundation.h>
#import <sys/file.h>
#import <fcntl.h>
#import <unistd.h>
#import <errno.h>
#import <stdlib.h>
#import <string.h>
extern char *psx_version(void),*psx_settings_json(void),*psx_factory_settings_json(void),*psx_snapshot_json(void),*psx_apply_settings(const char *),*psx_poll_update(void);
extern void psx_skip_update(const char *),psx_set_debug(int),psx_string_free(char *);
static NSString *const Domain=@"com.jamiejanssen.psxsimlinkbridge.v2";
static NSString *const Reopen=@"com.jamiejanssen.psxsimlinkbridge.v2.show";
static NSUserDefaults *Defaults(void){return [[NSUserDefaults alloc] initWithSuiteName:Domain];}
static NSArray *Keys(void){return @[@"host",@"port",@"offset",@"minimized",@"updates",@"skipped"];}
char *psx_defaults_json(void){
    @autoreleasepool{
        NSUserDefaults *d=Defaults();NSMutableDictionary *v=[NSMutableDictionary dictionary];
        for(NSString *k in Keys()){id x=[d objectForKey:k];if([x isKindOfClass:NSString.class]||[x isKindOfClass:NSNumber.class])v[k]=x;}
        NSData *data=[NSJSONSerialization dataWithJSONObject:v options:0 error:NULL];
        NSString *s=[[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];return strdup(s.UTF8String?:"{}");
    }
}
void psx_store_defaults_json(const char *p){
    @autoreleasepool{
        if(!p)return;
        id v=[NSJSONSerialization JSONObjectWithData:[NSData dataWithBytes:p length:strlen(p)] options:0 error:NULL];
        if(![v isKindOfClass:NSDictionary.class])return;
        NSUserDefaults *d=Defaults();for(NSString *k in Keys())if(v[k])[d setObject:v[k] forKey:k];
    }
}
void psx_free_c_string(char *p){free(p);}
int psx_lock_instance(void){
    @autoreleasepool{
        NSString *cache=[NSSearchPathForDirectoriesInDomains(NSCachesDirectory,NSUserDomainMask,YES) firstObject];
        if(!cache)return -1;NSString *dir=[cache stringByAppendingPathComponent:Domain];
        if(![[NSFileManager defaultManager] createDirectoryAtPath:dir withIntermediateDirectories:YES attributes:nil error:NULL])return -1;
        int fd=open([dir stringByAppendingPathComponent:@"bridge.lock"].fileSystemRepresentation,O_CREAT|O_RDWR|O_CLOEXEC,0600);
        if(fd<0)return -1;if(flock(fd,LOCK_EX|LOCK_NB)==0)return 1;
        int e=errno;close(fd);return (e==EWOULDBLOCK||e==EAGAIN)?0:-1;
    }
}
void psx_notify_existing(void){@autoreleasepool{[[NSDistributedNotificationCenter defaultCenter] postNotificationName:Reopen object:nil userInfo:nil deliverImmediately:YES];}}
static NSString *Take(char *p){if(!p)return @"";NSString *s=[NSString stringWithUTF8String:p]?:@"";psx_string_free(p);return s;}
static NSDictionary *JSON(char *p){if(!p)return nil;id v=[NSJSONSerialization JSONObjectWithData:[Take(p) dataUsingEncoding:NSUTF8StringEncoding] options:0 error:NULL];return [v isKindOfClass:NSDictionary.class]?v:nil;}
static NSTextField *Label(NSView *v,NSString *s,CGFloat x,CGFloat y,CGFloat w,CGFloat h,CGFloat size,NSColor *color){
    NSTextField *f=[NSTextField labelWithString:s?:@""];f.frame=NSMakeRect(x,y,w,h);f.font=[NSFont systemFontOfSize:size];f.textColor=color;f.lineBreakMode=NSLineBreakByTruncatingTail;[v addSubview:f];return f;
}
static void Text(NSTextField *f,NSString *s){if(s&&![f.stringValue isEqualToString:s])f.stringValue=s;}
static NSButton *Button(NSView *v,NSString *s,CGFloat x,CGFloat y,CGFloat w,id target,SEL action){
    NSButton *b=[NSButton buttonWithTitle:s target:target action:action];b.bezelStyle=NSBezelStyleRounded;b.frame=NSMakeRect(x,y,w,30);[v addSubview:b];return b;
}
static void Rule(NSView *v,CGFloat y){NSBox *b=[[NSBox alloc] initWithFrame:NSMakeRect(20,y,470,1)];b.boxType=NSBoxSeparator;[v addSubview:b];}
static void Clamp(NSWindow *w){
    NSArray<NSScreen *> *screens=NSScreen.screens;if(!screens.count)return;NSRect f=w.frame;
    NSScreen *best=NSScreen.mainScreen?:screens.firstObject;CGFloat area=0;
    for(NSScreen *s in screens){NSRect i=NSIntersectionRect(f,s.visibleFrame);CGFloat a=i.size.width*i.size.height;if(a>area){area=a;best=s;}}
    NSRect r=best.visibleFrame;NSPoint p=NSMakePoint(MAX(NSMinX(r),MIN(NSMinX(f),NSMaxX(r)-NSWidth(f))),MAX(NSMinY(r),MIN(NSMinY(f),NSMaxY(r)-NSHeight(f))));
    if(!NSEqualPoints(p,f.origin))[w setFrameOrigin:p];
}
static NSImage *Badge(BOOL good){
    NSString *p=[NSBundle.mainBundle pathForResource:@"psx" ofType:@"icns"];
    NSImage *base=p?[[NSImage alloc] initWithContentsOfFile:p]:nil;
    if(!base)base=[NSImage imageWithSystemSymbolName:@"airplane" accessibilityDescription:@"PSX"];
    NSImage *image=[NSImage imageWithSize:NSMakeSize(22,18) flipped:NO drawingHandler:^BOOL(NSRect rect){
        (void)rect;[base drawInRect:NSMakeRect(0,0,18,18) fromRect:NSZeroRect operation:NSCompositingOperationSourceOver fraction:1];
        [[NSColor colorWithWhite:0.15 alpha:1] setFill];[[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(13,0,9,9)] fill];
        [(good?NSColor.systemGreenColor:NSColor.systemOrangeColor) setFill];[[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(14,1,7,7)] fill];return YES;
    }];image.template=NO;return image;
}
@interface BridgeUI:NSObject<NSApplicationDelegate,NSWindowDelegate>
@property(nonatomic,strong) NSWindow *main;
@property(nonatomic,strong) NSPanel *settings,*debug,*update;
@property(nonatomic,strong) NSStatusItem *status;
@property(nonatomic,strong) NSMenuItem *statusLine;
@property(nonatomic,strong) NSTextField *psx,*sim,*rx,*tx,*squawk,*host,*port,*offset,*error;
@property(nonatomic,strong) NSMutableArray<NSTextField *> *flight;
@property(nonatomic,strong) NSButton *minimized,*updates;
@property(nonatomic,strong) NSTextView *logs;
@property(nonatomic,strong) NSTimer *timer;
@property(nonatomic,strong) NSDictionary *pending;
@property(nonatomic,copy) NSString *version;
@property(nonatomic) BOOL startMinimized,startDebug,good,haveBadge,headless;
@property(nonatomic,strong) NSDictionary *initialUpdate;
@end
@implementation BridgeUI
- (void)activate{[NSApp activateIgnoringOtherApps:YES];}
- (NSPanel *)panel:(NSString *)title size:(NSSize)size{
    NSPanel *p=[[NSPanel alloc] initWithContentRect:NSMakeRect(0,0,size.width,size.height) styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable backing:NSBackingStoreBuffered defer:NO];
    p.title=title;p.releasedWhenClosed=NO;p.delegate=self;p.hidesOnDeactivate=NO;[p center];return p;
}
- (NSMenuItem *)item:(NSString *)title action:(SEL)a key:(NSString *)key menu:(NSMenu *)m{
    NSMenuItem *i=[[NSMenuItem alloc] initWithTitle:title action:a keyEquivalent:key];i.target=self;[m addItem:i];return i;
}
- (void)menu{
    NSMenu *m=[[NSMenu alloc] initWithTitle:@"PSX Simlink Bridge"];m.autoenablesItems=NO;
    self.statusLine=[self item:@"Waiting for connection" action:NULL key:@"" menu:m];self.statusLine.enabled=NO;
    [m addItem:NSMenuItem.separatorItem];[self item:@"Show / Hide Window" action:@selector(toggle:) key:@"" menu:m];
    [self item:@"Settings…" action:@selector(openSettings:) key:@"," menu:m];[self item:@"Debug…" action:@selector(openDebug:) key:@"" menu:m];
    [self item:@"About PSX Simlink Bridge" action:@selector(about:) key:@"" menu:m];[m addItem:NSMenuItem.separatorItem];[self item:@"Quit" action:@selector(quit:) key:@"q" menu:m];
    self.status=[NSStatusBar.systemStatusBar statusItemWithLength:NSVariableStatusItemLength];self.status.button.image=Badge(NO);self.status.menu=m;
    NSMenu *bar=[[NSMenu alloc] initWithTitle:@""];NSMenuItem *root=[[NSMenuItem alloc] initWithTitle:@"PSX Simlink Bridge" action:NULL keyEquivalent:@""];[bar addItem:root];
    NSMenu *app=[[NSMenu alloc] initWithTitle:@"PSX Simlink Bridge"];[self item:@"About PSX Simlink Bridge" action:@selector(about:) key:@"" menu:app];
    [self item:@"Settings…" action:@selector(openSettings:) key:@"," menu:app];[self item:@"Debug…" action:@selector(openDebug:) key:@"" menu:app];
    [app addItem:NSMenuItem.separatorItem];[self item:@"Quit PSX Simlink Bridge" action:@selector(quit:) key:@"q" menu:app];root.submenu=app;NSApp.mainMenu=bar;
}
- (void)window{
    self.main=[[NSWindow alloc] initWithContentRect:NSMakeRect(0,0,510,380) styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskMiniaturizable backing:NSBackingStoreBuffered defer:NO];
    NSWindow *w=self.main;w.title=[NSString stringWithFormat:@"PSX Simlink Bridge %@",self.version];w.releasedWhenClosed=NO;w.delegate=self;w.hidesOnDeactivate=NO;
    NSView *v=w.contentView;NSColor *label=NSColor.labelColor,*muted=NSColor.secondaryLabelColor;
    Label(v,@"PSX",20,342,80,22,14,label);self.psx=Label(v,@"Connecting",104,342,270,22,14,NSColor.systemOrangeColor);
    self.rx=Label(v,@"RX 0.0 Hz",380,342,110,22,13,muted);self.rx.alignment=NSTextAlignmentRight;
    Label(v,@"SimLink",20,312,80,22,14,label);self.sim=Label(v,@"Searching",104,312,270,22,14,NSColor.systemOrangeColor);
    self.tx=Label(v,@"TX 0.0 Hz",380,312,110,22,13,muted);self.tx.alignment=NSTextAlignmentRight;
    Rule(v,299);Label(v,@"LIVE FLIGHT DATA",20,272,470,20,12,muted);
    NSArray *names=@[@"Latitude",@"Longitude",@"Altitude",@"True HDG",@"Mag HDG",@"Bank",@"IAS",@"TAS",@"GS"];self.flight=[NSMutableArray array];
    for(NSUInteger i=0;i<names.count;i++){
        CGFloat x=20+(i%3)*160,y=249-(i/3)*59;Label(v,names[i],x,y,155,18,12,muted);
        NSTextField *f=Label(v,@"—",x,y-28,155,28,21,label);f.font=[NSFont monospacedDigitSystemFontOfSize:21 weight:NSFontWeightRegular];[self.flight addObject:f];
    }
    self.squawk=Label(v,@"Squawk —",20,75,240,22,13,muted);Rule(v,66);
    Button(v,@"Settings…",17,19,108,self,@selector(openSettings:));Button(v,@"Debug…",128,19,100,self,@selector(openDebug:));
    Button(v,@"About",231,19,100,self,@selector(about:));Button(v,@"Quit",393,19,100,self,@selector(quit:));
    [w center];[w setFrameUsingName:@"PSXSimlinkBridge.MainWindow"];[w setFrameAutosaveName:@"PSXSimlinkBridge.MainWindow"];Clamp(w);
}
- (void)applicationDidFinishLaunching:(NSNotification *)n{
    (void)n;self.version=Take(psx_version());
    if(self.headless){if(self.initialUpdate)[self showUpdate:self.initialUpdate];else[NSApp stop:nil];return;}
    [self window];[self menu];
    [[NSDistributedNotificationCenter defaultCenter] addObserver:self selector:@selector(reopen:) name:Reopen object:nil];
    self.timer=[NSTimer timerWithTimeInterval:0.5 target:self selector:@selector(tick:) userInfo:nil repeats:YES];
    [[NSRunLoop mainRunLoop] addTimer:self.timer forMode:NSRunLoopCommonModes];
    if(!self.startMinimized)[self show];if(self.startDebug)[self openDebug:nil];[self tick:nil];
}
- (void)show{if(self.headless)return;Clamp(self.main);if(self.main.miniaturized)[self.main deminiaturize:nil];[self.main makeKeyAndOrderFront:nil];[self activate];}
- (void)reopen:(NSNotification *)n{(void)n;[self show];}
- (BOOL)applicationShouldHandleReopen:(NSApplication *)a hasVisibleWindows:(BOOL)v{(void)a;(void)v;[self show];return YES;}
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)a{(void)a;return NO;}
- (BOOL)windowShouldClose:(NSWindow *)w{
    if(w==self.debug)psx_set_debug(0);if(w==self.update){[self later:nil];return NO;}[w orderOut:nil];return NO;
}
- (void)windowDidMiniaturize:(NSNotification *)n{if(n.object==self.main)[self.main orderOut:nil];}
- (void)toggle:(id)s{(void)s;if(self.main.visible&&!self.main.miniaturized)[self.main orderOut:nil];else[self show];}
- (void)quit:(id)s{[NSApp terminate:s];}
- (void)about:(id)s{
    (void)s;[self activate];[NSApp orderFrontStandardAboutPanelWithOptions:@{@"ApplicationName":@"PSX Simlink Bridge",@"ApplicationVersion":self.version,@"Version":self.version,@"Credits":[[NSAttributedString alloc] initWithString:@"Developed by Jamie Janssen\nPowered by the official Navigraph Simlink Source SDK\nWritten in Rust\nhttps://github.com/JamieJanssen/PSX-Simlink-Bridge-v2"]}];
}
- (NSTextField *)edit:(NSView *)v title:(NSString *)t y:(CGFloat)y{
    Label(v,t,20,y,153,23,13,NSColor.labelColor);NSTextField *f=[[NSTextField alloc] initWithFrame:NSMakeRect(178,y,215,24)];[v addSubview:f];return f;
}
- (void)fill:(NSDictionary *)c{
    self.host.stringValue=c[@"host"]?:@"127.0.0.1";self.port.stringValue=[c[@"port"] description]?:@"10747";self.offset.stringValue=[c[@"offset"] description]?:@"-17";
    self.minimized.state=[c[@"minimized"] boolValue]?NSControlStateValueOn:NSControlStateValueOff;self.updates.state=[c[@"updates"] boolValue]?NSControlStateValueOn:NSControlStateValueOff;self.error.stringValue=@"";
}
- (void)openSettings:(id)s{
    (void)s;if(!self.settings){
        self.settings=[self panel:@"Settings" size:NSMakeSize(415,307)];NSView *v=self.settings.contentView;
        self.host=[self edit:v title:@"PSX Host" y:261];self.port=[self edit:v title:@"PSX Port" y:222];self.offset=[self edit:v title:@"Position offset (m)" y:183];
        self.minimized=[NSButton checkboxWithTitle:@"Start minimized" target:nil action:NULL];self.minimized.frame=NSMakeRect(20,144,370,23);[v addSubview:self.minimized];
        Label(v,@"Use --headless to start without a window or status icon.",20,116,380,22,12,NSColor.secondaryLabelColor);
        self.updates=[NSButton checkboxWithTitle:@"Check for updates" target:nil action:NULL];self.updates.frame=NSMakeRect(20,87,370,23);[v addSubview:self.updates];
        self.error=Label(v,@"",20,56,380,24,12,NSColor.systemRedColor);Button(v,@"Default",16,15,96,self,@selector(factory:));
        Button(v,@"Cancel",215,15,90,self,@selector(cancel:)).keyEquivalent=@"\e";Button(v,@"Save",308,15,90,self,@selector(save:)).keyEquivalent=@"\r";
    }
    if(!self.settings.visible)[self fill:JSON(psx_settings_json())];[self.settings makeKeyAndOrderFront:nil];[self activate];
}
- (void)factory:(id)s{(void)s;[self fill:JSON(psx_factory_settings_json())];}
- (void)cancel:(id)s{(void)s;[self.settings orderOut:nil];}
- (void)save:(id)s{
    (void)s;NSDictionary *c=@{@"host":self.host.stringValue,@"port":self.port.stringValue,@"offset":self.offset.stringValue,@"minimized":@(self.minimized.state==NSControlStateValueOn),@"updates":@(self.updates.state==NSControlStateValueOn)};
    NSString *v=[[NSString alloc] initWithData:[NSJSONSerialization dataWithJSONObject:c options:0 error:NULL] encoding:NSUTF8StringEncoding];
    NSString *e=Take(psx_apply_settings(v.UTF8String));if(e.length){self.error.stringValue=e;return;}
    if(self.updates.state!=NSControlStateValueOn){[self.update orderOut:nil];self.pending=nil;}[self.settings orderOut:nil];
}
- (void)openDebug:(id)s{
    (void)s;if(!self.debug){
        self.debug=[self panel:@"Debug" size:NSMakeSize(750,450)];self.debug.styleMask|=NSWindowStyleMaskResizable;
        NSScrollView *scroll=[[NSScrollView alloc] initWithFrame:self.debug.contentView.bounds];scroll.autoresizingMask=NSViewWidthSizable|NSViewHeightSizable;scroll.hasVerticalScroller=YES;
        self.logs=[[NSTextView alloc] initWithFrame:scroll.contentView.bounds];self.logs.editable=NO;self.logs.selectable=YES;self.logs.font=[NSFont monospacedSystemFontOfSize:12 weight:NSFontWeightRegular];
        self.logs.verticallyResizable=YES;self.logs.horizontallyResizable=NO;self.logs.autoresizingMask=NSViewWidthSizable;self.logs.textContainer.widthTracksTextView=YES;scroll.documentView=self.logs;[self.debug.contentView addSubview:scroll];
    }psx_set_debug(1);[self.debug makeKeyAndOrderFront:nil];[self activate];
}
- (void)showUpdate:(NSDictionary *)u{
    if(self.update.visible)return;self.pending=u;self.update=[self panel:@"Update available" size:NSMakeSize(420,184)];NSView *v=self.update.contentView;
    Label(v,@"A new version of PSX Simlink Bridge is available.",20,143,380,24,13,NSColor.labelColor);
    Label(v,[NSString stringWithFormat:@"Installed: %@",self.version],20,110,380,24,13,NSColor.labelColor);
    Label(v,[NSString stringWithFormat:@"Available: %@",u[@"version"]],20,83,380,24,13,NSColor.labelColor);
    Button(v,@"Skip version",16,19,116,self,@selector(skip:));Button(v,@"Later",200,19,90,self,@selector(later:));Button(v,@"Download",295,19,108,self,@selector(download:)).keyEquivalent=@"\r";
    [self.update makeKeyAndOrderFront:nil];[self activate];
}
- (void)later:(id)s{(void)s;[self.update orderOut:nil];self.pending=nil;if(self.headless){[NSApp stop:nil];NSEvent *wake=[NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint modifierFlags:0 timestamp:0 windowNumber:0 context:nil subtype:0 data1:0 data2:0];[NSApp postEvent:wake atStart:YES];}}
- (void)skip:(id)s{NSString *v=self.pending[@"version"];if(v.length)psx_skip_update(v.UTF8String);[self later:s];}
- (void)download:(id)s{NSString *u=self.pending[@"url"];if([u hasPrefix:@"https://github.com/JamieJanssen/PSX-Simlink-Bridge-v2/releases/download/"]){NSURL *url=[NSURL URLWithString:u];if(url)[[NSWorkspace sharedWorkspace] openURL:url];}[self later:s];}
- (void)tick:(NSTimer *)timer{
    (void)timer;NSDictionary *d=JSON(psx_snapshot_json());
    if(d){
        BOOL psx=[d[@"psx"] boolValue],sim=[d[@"simlink"] boolValue],good=psx&&sim;
        if(!self.haveBadge||self.good!=good){self.haveBadge=YES;self.good=good;self.status.button.image=Badge(good);self.statusLine.title=good?@"Connected":@"Waiting for connection";self.status.button.toolTip=good?@"PSX Simlink Bridge — Connected":@"PSX Simlink Bridge — Waiting for connection";}
        if(self.main.visible&&!self.main.miniaturized){
            Text(self.psx,d[@"psx_status"]);self.psx.textColor=psx?NSColor.systemGreenColor:NSColor.systemOrangeColor;Text(self.sim,d[@"simlink_status"]);self.sim.textColor=sim?NSColor.systemGreenColor:NSColor.systemOrangeColor;
            Text(self.rx,[NSString stringWithFormat:@"RX %.1f Hz",[d[@"rx"] doubleValue]]);Text(self.tx,[NSString stringWithFormat:@"TX %.1f Hz",[d[@"tx"] doubleValue]]);
            NSArray *values=d[@"flight"];if(values.count==10){for(NSUInteger i=0;i<9;i++)Text(self.flight[i],values[i]);Text(self.squawk,[NSString stringWithFormat:@"Squawk %@",values[9]]);}
        }
        if(self.debug.visible){NSString *s=d[@"logs"]?:@"";if(![self.logs.string isEqualToString:s]){self.logs.string=s;[self.logs scrollRangeToVisible:NSMakeRange(s.length,0)];}}
    }NSDictionary *u=JSON(psx_poll_update());if(u)[self showUpdate:u];
}
- (void)applicationWillTerminate:(NSNotification *)n{(void)n;[self.timer invalidate];[[NSDistributedNotificationCenter defaultCenter] removeObserver:self];if(self.status)[NSStatusBar.systemStatusBar removeStatusItem:self.status];}
@end
void psx_run_app(int minimized,int debug,int headless,const char *initialUpdate){
    @autoreleasepool{
        NSApplication *app=[NSApplication sharedApplication];[app setActivationPolicy:NSApplicationActivationPolicyAccessory];
        BridgeUI *ui=[BridgeUI new];ui.startMinimized=minimized!=0;ui.startDebug=debug!=0;ui.headless=headless!=0;if(initialUpdate){id value=[NSJSONSerialization JSONObjectWithData:[NSData dataWithBytes:initialUpdate length:strlen(initialUpdate)] options:0 error:NULL];if([value isKindOfClass:NSDictionary.class])ui.initialUpdate=value;}app.delegate=ui;[app run];app.delegate=nil;
    }
}
