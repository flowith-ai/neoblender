# Metal command pressure

## What the application can observe

Check [command-buffer status](https://developer.apple.com/documentation/metal/mtlcommandbufferstatus)
after completion. Reject errors including device loss and [system timeout](https://developer.apple.com/documentation/metal/mtlcommandbuffererror-swift.struct/code/timeout).
Measure [GPU end minus GPU start](https://developer.apple.com/documentation/metal/mtlcommandbuffer/gpustarttime)
only after completion. Both timestamps must be finite, positive and strictly ordered.
This interval may include contention. Never subtract estimated time for other clients.
A host-side check cannot preempt work already committed to Metal.

## Completed work

The 100 ms threshold is an audit point. The native still targets of 20 and 12 ms
also govern future work only. Keep every completed result with valid timestamps,
including intervals above 250 ms and sustained runs of slow commands. Apple's
[discussion of hangs](https://developer.apple.com/documentation/xcode/understanding-hangs-in-your-app)
concerns an unresponsive main run loop. It gives no basis for rejecting a successful
Metal command. The Studio's independent FIFO lease still limits total worker time.

In the December 26 Studio capture at cbc69aa5, five successful Metal completions
triggered the former abort gate at 101.255, 129.932, 149.137, 165.495 and 193.860 ms.
In matched 8,192-triangle probes, waiting for lower load changed the mask dispatch
from 109.145 to 1.635 ms and the fully reused pipe dispatch from 103.394 to 1.777 ms.
Submission-to-start and completion callbacks each took less than 1 ms on those
two slow commands. The chosen stop accommodates those completed outliers while
still stopping the old 56,644-triangle grass batch at 278.085 ms and the
half-second and longer stalls in earlier unbounded preparation. The probes cannot
identify the cause of every old stall or establish an OS watchdog duration.

## Bounded feedback

Keep the original 8,192-triangle, 32 MiB upload and path grid ceilings.
A slow completion can trigger one smaller probe. The row predictor retains
the nominal grant separately. A recorded slow row cannot keep forcing the
probe size after the probe ends. An ineffective reduction yields, restores
the nominal grant and defers the next trial. A sustained stream also yields
2 ms per consecutive slow completion after the first. These are local pacing
choices. A single row remains possible for a natural tail or when a wider
strip already exceeds the queue capacity.

## Interrupted work

Only a failed Metal command in the Metal command buffer error domain with
an internal error and the exact driver callback
`kIOGPUCommandBufferCallbackErrorImpactingInteractivity` qualifies.
A driver hang, a timeout, device loss and invalid completion timestamps stop
the render. The renderer never simulates a driver fault in a hardware test.

* In a static adaptive instanced render, retire all queued writers before
  restarting the affected sample group once at a lower row or stage limit.
  Retain the original sample IDs. Reconstruct only after successful trace
  and shadow work. Once reconstruction can have touched history, stop on error.
* In an eligible native still, save the affected strip's film planes,
  adaptive half sums and counters. Restore those exact values before
  re-encoding smaller strips at the same sample position. The first sample
  overwrites the film. A missing safe snapshot, a second interruption in the
  same pass or an indivisible dispatch ends recovery.

This mechanism covers trace work with a verified rollback boundary. It does
not retry geometry builds, publication of accumulated pixels or denoiser
commands. The Studio observer verifies recovery messages separately from
completed command clocks. A contested image can be inspected without using
its ticket as performance evidence.
