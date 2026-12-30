import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { act, render, screen, fireEvent } from "@testing-library/react";
import {
  applyUpdate,
  registerServiceWorker,
  resetForTests,
  updateAvailable,
} from "../service-worker";
import { UpdatePrompt } from "../../components/update-prompt";

class FakeWorker extends EventTarget {
  state: ServiceWorkerState = "installing";
  postMessage = vi.fn();

  install() {
    this.state = "installed";
    this.dispatchEvent(new Event("statechange"));
  }
}

class FakeRegistration extends EventTarget {
  installing: FakeWorker | null = null;
  waiting: FakeWorker | null = null;
  update = vi.fn(() => Promise.resolve());

  /** The browser found a new sw.js and began installing it. */
  find(worker: FakeWorker) {
    this.installing = worker;
    this.dispatchEvent(new Event("updatefound"));
  }
}

class FakeContainer extends EventTarget {
  controller: FakeWorker | null;
  registration = new FakeRegistration();
  register = vi.fn(() => Promise.resolve(this.registration));

  constructor(controlled: boolean) {
    super();
    this.controller = controlled ? new FakeWorker() : null;
  }
}

async function register(container: FakeContainer) {
  await registerServiceWorker(container as unknown as ServiceWorkerContainer);
}

describe("service worker updates", () => {
  let reload: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    resetForTests();
    vi.useFakeTimers();
    reload = vi.fn();
    vi.stubGlobal("location", { ...window.location, reload });
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("registers /sw.js", async () => {
    const container = new FakeContainer(false);
    await register(container);
    expect(container.register).toHaveBeenCalledWith("/sw.js");
  });

  it("offers nothing at the first install", async () => {
    const container = new FakeContainer(false);
    await register(container);
    const worker = new FakeWorker();
    container.registration.find(worker);
    worker.install();
    expect(updateAvailable()).toBe(false);
  });

  it("offers a build installed while another controls the page", async () => {
    const container = new FakeContainer(true);
    await register(container);
    const worker = new FakeWorker();
    container.registration.find(worker);
    expect(updateAvailable()).toBe(false);
    worker.install();
    expect(updateAvailable()).toBe(true);
  });

  it("switches to a build left waiting by an earlier visit, without offering a reload", async () => {
    const container = new FakeContainer(true);
    const worker = new FakeWorker();
    worker.state = "installed";
    container.registration.waiting = worker;
    await register(container);
    expect(worker.postMessage).toHaveBeenCalledWith({ type: "activate" });
    expect(updateAvailable()).toBe(false);
    container.dispatchEvent(new Event("controllerchange"));
    expect(reload).not.toHaveBeenCalled();
  });

  it("switches only when asked, then reloads once the new build is in control", async () => {
    const container = new FakeContainer(true);
    await register(container);
    const worker = new FakeWorker();
    container.registration.find(worker);
    worker.install();

    // The first install's claim also changes the controller: no reload.
    container.dispatchEvent(new Event("controllerchange"));
    expect(reload).not.toHaveBeenCalled();
    expect(worker.postMessage).not.toHaveBeenCalled();

    applyUpdate();
    expect(worker.postMessage).toHaveBeenCalledWith({ type: "activate" });
    expect(reload).not.toHaveBeenCalled();
    container.dispatchEvent(new Event("controllerchange"));
    expect(reload).toHaveBeenCalledTimes(1);
  });

  it("reloads at once when another page already switched to the new build", async () => {
    const container = new FakeContainer(true);
    await register(container);
    const worker = new FakeWorker();
    container.registration.find(worker);
    worker.install();
    worker.state = "activated";

    applyUpdate();
    expect(worker.postMessage).not.toHaveBeenCalled();
    expect(reload).toHaveBeenCalledTimes(1);
  });

  it("looks for a new build every half hour and when the page is shown again", async () => {
    const container = new FakeContainer(true);
    await register(container);
    expect(container.registration.update).not.toHaveBeenCalled();

    vi.advanceTimersByTime(30 * 60 * 1000);
    expect(container.registration.update).toHaveBeenCalledTimes(1);

    document.dispatchEvent(new Event("visibilitychange"));
    expect(container.registration.update).toHaveBeenCalledTimes(2);
  });

  it("the prompt appears with the update and stays away once dismissed", async () => {
    const container = new FakeContainer(true);
    await register(container);
    render(<UpdatePrompt />);
    expect(screen.queryByRole("status")).not.toBeInTheDocument();

    const worker = new FakeWorker();
    act(() => {
      container.registration.find(worker);
      worker.install();
    });
    expect(screen.getByRole("status")).toHaveTextContent("A new version of Burst is available.");

    fireEvent.click(screen.getByRole("button", { name: "Reload" }));
    expect(worker.postMessage).toHaveBeenCalledWith({ type: "activate" });

    fireEvent.click(screen.getByRole("button", { name: "Later" }));
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });
});
