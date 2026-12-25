import {
  AfterViewInit,
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  OnDestroy,
  inject,
  signal,
  computed,
} from '@angular/core';
import { NgStyle } from '@angular/common';
import { OsWindowService, WindowResizeDirection } from '../../core/os-window/os-window.service';
import { WindowControlsComponent } from '../window-controls/window-controls.component';
import { DesignSystemComponent } from '../design-system/design-system.component';

@Component({
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [NgStyle, WindowControlsComponent, DesignSystemComponent],
  selector: 'app-window-frame',
  styleUrl: './window-frame.component.css',
  templateUrl: './window-frame.component.html',
})
export class WindowFrameComponent implements AfterViewInit, OnDestroy {
  private readonly element = inject(ElementRef<HTMLElement>);
  private readonly osWindowService = inject(OsWindowService);
  private readonly designSystemVisible = signal(false);
  protected readonly isDebugBuild = this.osWindowService.isDebugBuild;
  protected readonly designSystemOpen = computed(
    () => this.isDebugBuild() && this.designSystemVisible(),
  );
  private resizeObserver: ResizeObserver | undefined;

  public ngAfterViewInit(): void {
    if (typeof ResizeObserver === 'undefined') {
      return;
    }

    this.resizeObserver = new ResizeObserver(() => void this.publishInteractiveRegions());
    this.resizeObserver.observe(this.element.nativeElement);
    void this.publishInteractiveRegions();
  }

  public ngOnDestroy(): void {
    this.resizeObserver?.disconnect();
  }

  private async publishInteractiveRegions(): Promise<void> {
    const host = this.element.nativeElement as HTMLElement;
    const frame = host.getBoundingClientRect();
    const regions = Array.from(host.querySelectorAll<HTMLElement>('[data-window-interactive]'))
      .map((element) => element.getBoundingClientRect())
      .map((rect) => ({
        x: rect.x - frame.x,
        y: rect.y - frame.y,
        width: rect.width,
        height: rect.height,
      }));

    await this.osWindowService.setWindowInteractiveRegions(regions);
  }

  protected async resizeWindow(direction: WindowResizeDirection): Promise<void> {
    await this.osWindowService.resizeWindow(direction);
  }

  protected async dragWindow(): Promise<void> {
    await this.osWindowService.dragWindow();
  }

  protected toggleDesignSystem(): void {
    if (this.isDebugBuild()) {
      this.designSystemVisible.update((visible) => !visible);
    }
  }

  protected closeDesignSystem(): void {
    this.designSystemVisible.set(false);
  }

  protected hasClientControls(): boolean {
    return this.osWindowService.hasClientControls();
  }

  protected hasLeftControls(): boolean {
    return this.osWindowService.controlsFor('left').length > 0;
  }

  protected hasRightControls(): boolean {
    return this.osWindowService.controlsFor('right').length > 0;
  }

  protected nativeStandardWindow(): boolean {
    return this.osWindowService.nativeStandardWindow();
  }

  protected titleBarStyle() {
    return this.osWindowService.titleBarStyle();
  }
}
