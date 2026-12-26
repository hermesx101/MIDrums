"""Report the devices available to the installed audio backends."""
import os
import torch
import onnxruntime as ort

requested = os.environ.get("MI_DRUMS_DEVICE", "")
device = "CPU"
if requested != "cpu" and torch.cuda.is_available():
    try:
        gpu = torch.device(requested or "cuda")
        torch.ones(1, device=gpu).add_(1).item()
        device = f"GPU (CUDA) - {torch.cuda.get_device_name(gpu)}"
    except RuntimeError:
        device = "CPU (CUDA check failed)"

hits = "GPU available" if requested != "cpu" and "CUDAExecutionProvider" in ort.get_available_providers() else "CPU"
print(f"Separation and beat tracking: {device}  /  Hit detection: {hits}")
