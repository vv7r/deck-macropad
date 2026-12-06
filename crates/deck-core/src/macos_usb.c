/*
 * macOS only: send the standard HID class request SET_IDLE (duration 0, all reports) to one interface of
 * the deck, as Windows does when it enumerates a HID interface. macOS skips it for vendor interfaces, and
 * the JieLi USB stack of the deck firmware only sends input reports (the 03 FA 20 answer) once it has
 * received SET_IDLE (custom_hid.c: cfg_done). The request goes through the device's control endpoint, so
 * it needs no exclusive access and works while the macOS HID driver owns the interface.
 *
 * macOS uniquement : envoie la requête de classe HID standard SET_IDLE (durée 0, tous les rapports) à une
 * interface du deck, comme le fait Windows lorsqu'il énumère une interface HID. macOS ne l'envoie pas aux
 * interfaces constructeur, et la pile USB JieLi du firmware n'envoie de rapports d'entrée (la réponse à
 * 03 FA 20) qu'après avoir reçu SET_IDLE (custom_hid.c : cfg_done). La requête passe par l'endpoint de
 * contrôle du périphérique : pas besoin d'accès exclusif, elle fonctionne alors que le pilote HID de macOS
 * tient l'interface.
 */
#include <CoreFoundation/CoreFoundation.h>
#include <IOKit/IOCFPlugIn.h>
#include <IOKit/IOKitLib.h>
#include <IOKit/usb/IOUSBLib.h>
#include <stdint.h>

static void set_number(CFMutableDictionaryRef dict, CFStringRef key, int value)
{
    CFNumberRef n = CFNumberCreate(kCFAllocatorDefault, kCFNumberIntType, &value);
    if (n) {
        CFDictionarySetValue(dict, key, n);
        CFRelease(n);
    }
}

static IOReturn set_idle_on(io_service_t service, uint8_t interface_number)
{
    IOCFPlugInInterface **plugin = NULL;
    IOUSBDeviceInterface **dev = NULL;
    SInt32 score = 0;
    IOReturn kr = IOCreatePlugInInterfaceForService(service, kIOUSBDeviceUserClientTypeID,
                                                    kIOCFPlugInInterfaceID, &plugin, &score);
    if (kr != kIOReturnSuccess || !plugin) {
        return kr ? kr : kIOReturnError;
    }
    HRESULT hr = (*plugin)->QueryInterface(plugin, CFUUIDGetUUIDBytes(kIOUSBDeviceInterfaceID), (LPVOID *)&dev);
    IODestroyPlugInInterface(plugin);
    if (hr != S_OK || !dev) {
        return kIOReturnError;
    }
    /* Opening is not required for control requests; when another client holds the device, try anyway.
     * L'ouverture n'est pas indispensable aux requêtes de contrôle ; si un autre client tient le
     * périphérique, on essaie quand même. */
    IOReturn opened = (*dev)->USBDeviceOpen(dev);
    IOUSBDevRequest req = {
        .bmRequestType = USBmakebmRequestType(kUSBOut, kUSBClass, kUSBInterface),
        .bRequest = 0x0A, /* SET_IDLE */
        .wValue = 0,      /* duration 0 (until a change), report ID 0 (all) / durée 0, report ID 0 (tous) */
        .wIndex = interface_number,
        .wLength = 0,
        .pData = NULL,
    };
    kr = (*dev)->DeviceRequest(dev, &req);
    if (opened == kIOReturnSuccess) {
        (*dev)->USBDeviceClose(dev);
    }
    (*dev)->Release(dev);
    return kr;
}

/* Returns the number of matching devices that accepted the request, or the last IOReturn error (negative
 * as an int) when none did; 0 = no device found.
 * Renvoie le nombre de périphériques correspondants qui ont accepté la requête, ou la dernière erreur
 * IOReturn (négative en int) si aucun ne l'a acceptée ; 0 = aucun périphérique trouvé. */
int deck_hid_set_idle(uint16_t vid, uint16_t pid, uint8_t interface_number)
{
    CFMutableDictionaryRef match = IOServiceMatching("IOUSBHostDevice");
    if (!match) {
        return (int)kIOReturnNoMemory;
    }
    set_number(match, CFSTR(kUSBVendorID), vid);
    set_number(match, CFSTR(kUSBProductID), pid);
    io_iterator_t it = 0;
    if (IOServiceGetMatchingServices(kIOMainPortDefault, match, &it) != KERN_SUCCESS) {
        return (int)kIOReturnError;
    }
    int ok = 0;
    IOReturn last = kIOReturnSuccess;
    io_service_t service;
    while ((service = IOIteratorNext(it))) {
        IOReturn kr = set_idle_on(service, interface_number);
        if (kr == kIOReturnSuccess) {
            ok++;
        } else {
            last = kr;
        }
        IOObjectRelease(service);
    }
    IOObjectRelease(it);
    return ok > 0 ? ok : (int)last;
}
