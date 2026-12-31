// Cria um segundo monitor virtual no runner do GitHub (que só tem uma tela), para
// provar a Dock em todos os monitores. Usa a API privada CGVirtualDisplay, a mesma
// dos testes do Chromium. Só para os prints: não vai no app.
// Uso: tela2 <largura> <altura>  (fica rodando; o monitor some quando ele morre)
#import <Foundation/Foundation.h>
#import <CoreGraphics/CoreGraphics.h>

@interface CGVirtualDisplayDescriptor : NSObject
@property(retain, nonatomic) dispatch_queue_t queue;
@property(retain, nonatomic) NSString *name;
@property(nonatomic) unsigned int maxPixelsHigh;
@property(nonatomic) unsigned int maxPixelsWide;
@property(nonatomic) CGSize sizeInMillimeters;
@property(nonatomic) unsigned int serialNum;
@property(nonatomic) unsigned int productID;
@property(nonatomic) unsigned int vendorID;
@property(copy, nonatomic) void (^terminationHandler)(id, id);
@end

@interface CGVirtualDisplayMode : NSObject
- (instancetype)initWithWidth:(unsigned int)width height:(unsigned int)height refreshRate:(double)rate;
@end

@interface CGVirtualDisplaySettings : NSObject
@property(retain, nonatomic) NSArray *modes;
@property(nonatomic) unsigned int hiDPI;
@end

@interface CGVirtualDisplay : NSObject
@property(readonly, nonatomic) unsigned int displayID;
- (instancetype)initWithDescriptor:(CGVirtualDisplayDescriptor *)descriptor;
- (BOOL)applySettings:(CGVirtualDisplaySettings *)settings;
@end

int main(int argc, const char *argv[]) {
  @autoreleasepool {
    unsigned int w = argc > 2 ? (unsigned int)atoi(argv[1]) : 1024;
    unsigned int h = argc > 2 ? (unsigned int)atoi(argv[2]) : 768;
    CGVirtualDisplayDescriptor *d = [CGVirtualDisplayDescriptor new];
    d.queue = dispatch_get_main_queue();
    d.name = @"Oficina tela 2";
    d.maxPixelsWide = w;
    d.maxPixelsHigh = h;
    d.sizeInMillimeters = CGSizeMake(w * 0.26, h * 0.26);
    d.serialNum = 2;
    d.productID = 0x1234;
    d.vendorID = 0x3456;
    d.terminationHandler = ^(id a, id b) { exit(0); };
    CGVirtualDisplay *display = [[CGVirtualDisplay alloc] initWithDescriptor:d];
    if (!display) { fprintf(stderr, "sem monitor virtual\n"); return 1; }
    CGVirtualDisplaySettings *s = [CGVirtualDisplaySettings new];
    s.hiDPI = 0;
    s.modes = @[[[CGVirtualDisplayMode alloc] initWithWidth:w height:h refreshRate:60]];
    if (![display applySettings:s]) { fprintf(stderr, "o monitor virtual recusou o modo\n"); return 1; }
    printf("monitor virtual %u\n", display.displayID);
    fflush(stdout);
    dispatch_main();
  }
}
