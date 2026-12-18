#import <AppKit/AppKit.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

extern void txt_event(int kind, const char *value);

@interface TxtOpenHandler : NSObject
@end
@implementation TxtOpenHandler
- (void)openDocuments:(NSAppleEventDescriptor *)event reply:(NSAppleEventDescriptor *)reply {
    NSAppleEventDescriptor *files = [event paramDescriptorForKeyword:keyDirectObject];
    for (NSInteger i = 1; i <= files.numberOfItems; i++) {
        NSURL *url = [[files descriptorAtIndex:i] fileURLValue];
        if (url.isFileURL) txt_event(0, url.fileSystemRepresentation);
    }
    [NSApp.windows.firstObject makeKeyAndOrderFront:nil];
}
@end

// Register before AppKit delivers the initial open-documents event.
// Leave winit's application delegate in place.
void txt_install(void) {
    [NSNotificationCenter.defaultCenter addObserverForName:NSApplicationWillFinishLaunchingNotification
        object:nil queue:nil usingBlock:^(NSNotification * __unused note) {
        static TxtOpenHandler *handler;
        handler = [TxtOpenHandler new];
        [NSAppleEventManager.sharedAppleEventManager setEventHandler:handler
            andSelector:@selector(openDocuments:reply:) forEventClass:kCoreEventClass
            andEventID:kAEOpenDocuments];
    }];
}

void txt_default(int markdown) {
    if (@available(macOS 12.0, *)) {
        NSURL *app = NSBundle.mainBundle.bundleURL;
        UTType *type = markdown ? [UTType typeWithFilenameExtension:@"md"] : UTTypePlainText;
        if (!type || ![app.pathExtension isEqual:@"app"]) {
            txt_event(1, "Run the installed txt.app to change defaults.");
            return;
        }
        [NSWorkspace.sharedWorkspace setDefaultApplicationAtURL:app toOpenContentType:type
            completionHandler:^(NSError *error) {
                if (error) txt_event(1, error.localizedDescription.UTF8String);
                else txt_event(2, markdown ? "Default for Markdown" : "Default for plain text");
            }];
    } else txt_event(1, "Changing defaults requires macOS 12 or later.");
}

// Ranges are in NSString's UTF-16 units. Rust discards stale revisions.
extern void txt_spelling(uint64_t revision, const NSRange *ranges, NSUInteger count);
void txt_check(const char *bytes, NSUInteger length, uint64_t revision) {
    NSString *text = [[NSString alloc] initWithBytes:bytes length:length encoding:NSUTF8StringEncoding];
    [NSSpellChecker.sharedSpellChecker requestCheckingOfString:text
        range:NSMakeRange(0, text.length) types:NSTextCheckingTypeSpelling
        options:nil inSpellDocumentWithTag:0
        completionHandler:^(NSInteger seq, NSArray<NSTextCheckingResult *> *results,
                            NSOrthography *language, NSInteger words) {
            (void)seq; (void)language; (void)words;
            NSMutableData *ranges = [NSMutableData data];
            for (NSTextCheckingResult *result in results) {
                if (result.resultType != NSTextCheckingTypeSpelling) continue;
                NSRange range = result.range;
                [ranges appendBytes:&range length:sizeof(range)];
            }
            txt_spelling(revision, ranges.bytes, ranges.length / sizeof(NSRange));
        }];
}

void txt_guesses(const char *bytes, NSUInteger length, void *context,
                 void (*append)(void *, const char *)) {
    NSString *word = [[NSString alloc] initWithBytes:bytes length:length encoding:NSUTF8StringEncoding];
    NSArray *choices = [NSSpellChecker.sharedSpellChecker guessesForWordRange:NSMakeRange(0, word.length)
        inString:word language:nil inSpellDocumentWithTag:0];
    for (NSString *choice in choices) append(context, choice.UTF8String);
}

// Adds a word to the user's macOS dictionary, which other apps share.
void txt_learn(const char *bytes, NSUInteger length) {
    NSString *word = [[NSString alloc] initWithBytes:bytes length:length encoding:NSUTF8StringEncoding];
    if (word.length) [NSSpellChecker.sharedSpellChecker learnWord:word];
}
