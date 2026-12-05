#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>

@interface HerdorcaReview : NSObject <WKNavigationDelegate>
@property(nonatomic, strong) WKWebView *view;
@property(nonatomic, strong) NSNumber *port;
@end

@implementation HerdorcaReview
- (void)webView:(WKWebView *)view decidePolicyForNavigationAction:(WKNavigationAction *)action
decisionHandler:(void (^)(WKNavigationActionPolicy))decide {
    NSURL *url = action.request.URL;
    BOOL local = [url.scheme isEqualToString:@"http"] && [url.host isEqualToString:@"127.0.0.1"]
        && [url.port isEqual:self.port] && !url.user && !url.password;
    decide(local ? WKNavigationActionPolicyAllow : WKNavigationActionPolicyCancel);
}
@end

void *herdorca_review_create(const char *address) {
    NSURL *url = [NSURL URLWithString:[NSString stringWithUTF8String:address]];
    if (![url.scheme isEqualToString:@"http"] || ![url.host isEqualToString:@"127.0.0.1"]
        || !url.port || url.user || url.password) return NULL;
    HerdorcaReview *review = [HerdorcaReview new];
    review.port = url.port;
    WKWebViewConfiguration *configuration = [WKWebViewConfiguration new];
    configuration.websiteDataStore = [WKWebsiteDataStore nonPersistentDataStore];
    review.view = [[WKWebView alloc] initWithFrame:NSZeroRect configuration:configuration];
    review.view.navigationDelegate = review;
    [review.view loadRequest:[NSURLRequest requestWithURL:url]];
    return (__bridge_retained void *)review;
}

void herdorca_review_hide(void *handle) {
    HerdorcaReview *review = (__bridge HerdorcaReview *)handle;
    review.view.hidden = YES;
}

void herdorca_review_show(void *handle, void *parent, double x, double y, double width, double height) {
    HerdorcaReview *review = (__bridge HerdorcaReview *)handle;
    NSView *root = (__bridge NSView *)parent;
    if (review.view.superview != root) {
        [review.view removeFromSuperview];
        [root addSubview:review.view];
    }
    if (!root.isFlipped) y = NSHeight(root.bounds) - y - height;
    [review.view setFrame:NSMakeRect(x, y, width, height)];
    review.view.hidden = NO;
}

void herdorca_review_destroy(void *handle) {
    HerdorcaReview *review = (__bridge_transfer HerdorcaReview *)handle;
    [review.view removeFromSuperview];
}
