import { describe, expect, it } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { VideoPanel } from "./VideoPanel";
import { ToastProvider } from "../../components/ui";
import { invokedCalls, makeRun, mockInvoke } from "../../test/utils";

const preview = {
  path: "/v/p/out/video.mp4",
  url: "http://127.0.0.1:41234/media/0123456789abcdef0123456789abcdef",
  relPath: "out/video.mp4",
  sizeBytes: 5_242_880,
  media: { durationSeconds: 15.2, width: 1920, height: 1080, videoCodec: "h264", audioCodec: "aac" },
  mediaError: null,
};

function renderPanel(latestVerify = makeRun({ stage: "stage:verify", summary: "Video verified." })) {
  return render(
    <ToastProvider>
      <VideoPanel projectId={4} latestVerify={latestVerify} refreshKey="1" />
    </ToastProvider>,
  );
}

describe("VideoPanel", () => {
  it("plays the final video from the URL Rust registered and shows its details and Verify result", async () => {
    mockInvoke({ video_preview: (a) => (a!.draft ? null : preview), open_video: () => null });
    renderPanel();
    const video = await screen.findByLabelText("Video out/video.mp4");
    expect(video).toHaveAttribute("src", "http://127.0.0.1:41234/media/0123456789abcdef0123456789abcdef");
    expect(screen.getByText("15.2 s")).toBeInTheDocument();
    expect(screen.getByText("1920×1080")).toBeInTheDocument();
    expect(screen.getByText("h264 + aac")).toBeInTheDocument();
    expect(screen.getByText("5.0 MB")).toBeInTheDocument();
    expect(screen.getByText("Video verified.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /Open in video player/ }));
    expect(invokedCalls("open_video")).toEqual([{ projectId: 4, draft: false }]);
  });

  it("falls back to the external player when the video cannot play inside Studio", async () => {
    mockInvoke({ video_preview: () => preview });
    renderPanel();
    fireEvent.error(await screen.findByLabelText("Video out/video.mp4"));
    expect(await screen.findByText("This system cannot play the video inside Studio")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Open in video player/ })).toBeInTheDocument();
  });

  it("says when there is no draft yet", async () => {
    mockInvoke({ video_preview: (a) => (a!.draft ? null : preview) });
    renderPanel();
    await screen.findByLabelText("Video out/video.mp4");
    await userEvent.click(screen.getByRole("radio", { name: "Draft" }));
    expect(await screen.findByText(/No draft \(out\/draft\.mp4\) yet/)).toBeInTheDocument();
    expect(invokedCalls("video_preview")).toContainEqual({ projectId: 4, draft: true });
  });
});
