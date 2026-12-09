import { describe, expect, it } from "vitest";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { OutputGallery } from "./OutputGallery";
import { ToastProvider } from "../../components/ui";
import { invokedCalls, mockInvoke } from "../../test/utils";

const PNG = "data:image/png;base64,iVBORw0KGgo=";

function renderGallery(stage: "sheet" | "still") {
  return render(
    <ToastProvider>
      <OutputGallery projectId={3} stage={stage} refreshKey="1" />
    </ToastProvider>,
  );
}

describe("OutputGallery", () => {
  it("shows the stills that exist in scene order and names the missing ones", async () => {
    mockInvoke({
      list_stage_images: () => [
        { relPath: "out/stills/intro@end.png", label: "intro", exists: true, sizeBytes: 204800, modified: 1 },
        { relPath: "out/stills/main@end.png", label: "main", exists: false, sizeBytes: null, modified: null },
        { relPath: "out/stills/outro@end.png", label: "outro", exists: true, sizeBytes: 3_500_000, modified: 1 },
      ],
      read_output_image: () => PNG,
      open_output_image: () => null,
    });
    renderGallery("still");
    const gallery = await screen.findByLabelText("Still images");
    expect(await within(gallery).findByAltText("intro")).toHaveAttribute("src", PNG);
    expect(within(gallery).getByText("200 KB")).toBeInTheDocument();
    expect(within(gallery).getByText("3.3 MB")).toBeInTheDocument();
    expect(within(gallery).getByText("Not made yet: main")).toBeInTheDocument();
    expect(invokedCalls("read_output_image")).toEqual(
      expect.arrayContaining([{ projectId: 3, relPath: "out/stills/intro@end.png" }, { projectId: 3, relPath: "out/stills/outro@end.png" }]),
    );
    expect(invokedCalls("read_output_image")).not.toContainEqual({ projectId: 3, relPath: "out/stills/main@end.png" });

    await userEvent.click(within(gallery).getByRole("button", { name: "Show outro" }));
    const dialog = screen.getByRole("dialog", { name: "outro" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Open in image viewer" }));
    expect(invokedCalls("open_output_image")).toEqual([{ projectId: 3, relPath: "out/stills/outro@end.png" }]);
  });

  it("explains when nothing has been made yet", async () => {
    mockInvoke({ list_stage_images: () => [{ relPath: "out/sheet.jpg", label: "Contact sheet", exists: false, sizeBytes: null, modified: null }] });
    renderGallery("sheet");
    expect(await screen.findByText(/No contact sheet yet/)).toBeInTheDocument();
  });

  it("shows a refused image as an error instead of a broken picture", async () => {
    mockInvoke({
      list_stage_images: () => [{ relPath: "out/sheet.jpg", label: "Contact sheet", exists: true, sizeBytes: 10, modified: 1 }],
      read_output_image: () => {
        throw "out/sheet.jpg: larger than 25 MB";
      },
    });
    renderGallery("sheet");
    expect(await screen.findByText("out/sheet.jpg: larger than 25 MB")).toBeInTheDocument();
  });
});
