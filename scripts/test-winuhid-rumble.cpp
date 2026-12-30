// Build only inside the reviewed SDK build tree. No driver or HID device is opened.
#include "WinUHidDevs/WinUHidXOne.cpp"
#include <cassert>
#include <cstdio>

static void feedback(void *context, BYTE left, BYTE right, BYTE lt, BYTE rt) {
    if (left) {
        assert(left == 50 && right == 0 && lt == 0 && rt == 0);
        SetEvent(context);
    }
}

int main() {
    WINUHID_XONE_INPUT_REPORT neutral;
    WinUHidXOneInitializeInputReport(&neutral);
    assert(neutral.LeftStickX == 0x8000 && neutral.RightStickY == 0x8000);
    assert(!neutral.LeftTrigger && !neutral.RightTrigger && !neutral.ButtonA);
    assert(neutral.Hat == 0 && neutral.BatteryLevel == 255);

    HANDLE ack = CreateEventW(nullptr, FALSE, FALSE, nullptr);
    assert(ack);
    for (int i = 0; i < 200; ++i) {
        ResetEvent(ack);
        auto pad = static_cast<PWINUHID_XONE_GAMEPAD>(
            HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, sizeof(WINUHID_XONE_GAMEPAD)));
        assert(pad);
        InitializeSRWLock(&pad->Lock);
        pad->Callback = feedback;
        pad->CallbackContext = ack;
        pad->RumbleUpdatedEvent = CreateEventW(nullptr, TRUE, TRUE, nullptr);
        assert(pad->RumbleUpdatedEvent);
        pad->RumbleState.MotorsEnabled = 1;
        pad->RumbleState.LeftMotor = 50;
        pad->RumbleState.Duration = 255;
        pad->RumbleState.Repeat = 255;
        pad->RumbleThread = CreateThread(nullptr, 0, XOneRumbleThreadProc, pad, 0, nullptr);
        assert(pad->RumbleThread);
        if (i % 2) {
            assert(WaitForSingleObject(ack, 2000) == WAIT_OBJECT_0);
        }
        // Destroy owns the zero-initialized allocation. Device remains null throughout.
        WinUHidXOneDestroy(pad);
    }
    CloseHandle(ack);
    puts("Neutral report and 200 shutdown cycles passed");
}
