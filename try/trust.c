// What the trust settings of each domain say, by the public calls alone.
// trust tally           of each domain: how many certificates, and what the call of their settings gives
// trust show NAME       the settings of the certificates whose summary is NAME, in the two domains that can change
#include <CoreFoundation/CoreFoundation.h>
#include <Security/Security.h>
#include <stdio.h>
#include <string.h>

static void tally(int domain) {
  CFArrayRef all = NULL;
  OSStatus status = SecTrustSettingsCopyCertificates(domain, &all);
  printf("domain %d: status %d, %ld certificates\n", domain, (int)status, all ? CFArrayGetCount(all) : -1);
  if (status) return;
  long none = 0, empty = 0, some = 0, other = 0, self = 0; OSStatus last = 0;
  for (CFIndex at = 0; at < CFArrayGetCount(all); at++) {
    SecCertificateRef one = (SecCertificateRef)CFArrayGetValueAtIndex(all, at);
    CFDataRef subject = SecCertificateCopyNormalizedSubjectSequence(one), issuer = SecCertificateCopyNormalizedIssuerSequence(one);
    self += subject && issuer && CFEqual(subject, issuer);
    CFArrayRef settings = NULL;
    OSStatus said = SecTrustSettingsCopyTrustSettings(one, domain, &settings);
    if (said == errSecItemNotFound) none++;
    else if (said) { other++; last = said; }
    else if (!settings) none++;
    else if (CFArrayGetCount(settings) == 0) empty++;
    else { if (some++ < 3) CFShow(settings); }
  }
  printf("  settings: %ld not found, %ld empty, %ld with entries, %ld other (last %d); %ld self-issued\n", none, empty, some, other, (int)last, self);
}

static void show(const char *name) {
  for (int domain = 0; domain < 2; domain++) {
    CFArrayRef all = NULL;
    OSStatus status = SecTrustSettingsCopyCertificates(domain, &all);
    if (status) { printf("domain %d: status %d\n", domain, (int)status); continue; }
    for (CFIndex at = 0; at < CFArrayGetCount(all); at++) {
      SecCertificateRef one = (SecCertificateRef)CFArrayGetValueAtIndex(all, at);
      CFStringRef summary = SecCertificateCopySubjectSummary(one); char text[200] = "";
      if (summary) CFStringGetCString(summary, text, sizeof text, kCFStringEncodingUTF8);
      if (strcmp(text, name)) continue;
      CFArrayRef settings = NULL;
      OSStatus said = SecTrustSettingsCopyTrustSettings(one, domain, &settings);
      printf("domain %d: %s: status %d, %ld entries\n", domain, text, (int)said, settings ? CFArrayGetCount(settings) : -1);
      for (CFIndex i = 0; settings && i < CFArrayGetCount(settings); i++) {
        CFDictionaryRef entry = CFArrayGetValueAtIndex(settings, i);
        CFIndex n = CFDictionaryGetCount(entry); const void *keys[16], *values[16];
        if (n > 16) continue;
        CFDictionaryGetKeysAndValues(entry, keys, values);
        for (CFIndex k = 0; k < n; k++) {
          char key[100] = ""; CFStringGetCString(keys[k], key, sizeof key, kCFStringEncodingUTF8);
          CFTypeRef value = values[k]; char said[200] = "?"; long long number = 0;
          if (CFGetTypeID(value) == CFNumberGetTypeID()) { CFNumberGetValue(value, kCFNumberSInt64Type, &number); snprintf(said, sizeof said, "%lld", number); }
          else if (CFGetTypeID(value) == CFStringGetTypeID()) CFStringGetCString(value, said, sizeof said, kCFStringEncodingUTF8);
          else if (CFGetTypeID(value) == SecPolicyGetTypeID()) {
            CFDictionaryRef of = SecPolicyCopyProperties((SecPolicyRef)value); CFTypeRef oid = of ? CFDictionaryGetValue(of, kSecPolicyOid) : NULL;
            char text[100] = "no oid"; if (oid && CFGetTypeID(oid) == CFStringGetTypeID()) CFStringGetCString(oid, text, sizeof text, kCFStringEncodingUTF8);
            snprintf(said, sizeof said, "policy %s", text);
          }
          printf("    [%ld] %s = %s\n", i, key, said);
        }
      }
    }
  }
}

int main(int count, char **given) {
  if (count > 2) show(given[2]); else for (int domain = 0; domain < 3; domain++) tally(domain);
  return 0;
}
