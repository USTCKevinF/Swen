#include <Security/Security.h>
#include <CoreFoundation/CoreFoundation.h>

// Each write uses a fresh account. Rust commits its reference before retiring
// the previous item. The key is never present in process arguments.
int32_t swen_keychain(int op, const char *service, const char *account,
                      const uint8_t *input, size_t len, uint8_t *output, size_t *capacity) {
    CFStringRef svc = CFStringCreateWithCString(NULL, service, kCFStringEncodingUTF8);
    CFStringRef acct = CFStringCreateWithCString(NULL, account, kCFStringEncodingUTF8);
    if (!svc || !acct) {
        if (svc) CFRelease(svc);
        if (acct) CFRelease(acct);
        return errSecParam;
    }
    CFMutableDictionaryRef query = CFDictionaryCreateMutable(NULL, 0,
        &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
    CFDictionarySetValue(query, kSecClass, kSecClassGenericPassword);
    CFDictionarySetValue(query, kSecAttrService, svc);
    CFDictionarySetValue(query, kSecAttrAccount, acct);
    OSStatus status = errSecParam;
    if (op == 1) {
        CFDataRef data = CFDataCreate(NULL, input, len);
        CFDictionarySetValue(query, kSecValueData, data);
        status = SecItemAdd(query, NULL);
        CFRelease(data);
    } else if (op == 2) {
        CFTypeRef data = NULL;
        CFDictionarySetValue(query, kSecReturnData, kCFBooleanTrue);
        CFDictionarySetValue(query, kSecMatchLimit, kSecMatchLimitOne);
        status = SecItemCopyMatching(query, &data);
        if (status == errSecSuccess) {
            if (!data || CFGetTypeID(data)!=CFDataGetTypeID() || CFDataGetLength(data)>(CFIndex)*capacity)
                status = errSecParam;
            else {
                *capacity = CFDataGetLength(data);
                CFDataGetBytes(data, CFRangeMake(0,*capacity), output);
            }
        }
        if (data) CFRelease(data);
    } else if (op == 3) {
        status = SecItemDelete(query);
    }
    CFRelease(query);
    CFRelease(svc);
    CFRelease(acct);
    return status;
}
