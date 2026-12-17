import { getIcon } from 'material-file-icons';

const IMAGE = /\.(png|jpe?g|gif|webp|avif|bmp|svg)$/i;

export const fileName = (path: string) => decodeURIComponent(path.split('#')[0].split('/').pop() ?? path);

function unavailable(path: string) {
  const note = document.createElement('p');
  note.className = 'text-fg-3 text-[12.5px]';
  note.textContent = `File unavailable: ${fileName(path)}`;
  return note;
}

function image(link: HTMLAnchorElement, path: string) {
  const picture = document.createElement('img');
  picture.src = link.href;
  picture.alt = link.textContent || fileName(path);
  picture.setAttribute('loading', 'lazy');
  picture.addEventListener('error', () => picture.replaceWith(unavailable(path)), { once: true });
  const wrap = document.createElement('a');
  wrap.href = link.href;
  wrap.append(picture);
  return wrap;
}

export function embedFiles(root: HTMLElement) {
  for (const old of root.querySelectorAll(':scope > .md-files')) old.remove();
  for (const link of root.querySelectorAll<HTMLAnchorElement>('a[data-file]')) {
    const filePath = (link.dataset.file ?? '').split('#')[0];
    link.target = '_blank';
    link.rel = 'noopener';
    if (IMAGE.test(filePath)) {
      const embed = image(link, filePath);
      link.after(embed);
      link.remove();
    } else if (fileName(filePath)) {
      const icon = getIcon(fileName(filePath));
      if (!link.querySelector('.md-file-icon')) {
        const wrap = document.createElement('span');
        wrap.className = 'md-file-icon';
        wrap.setAttribute('aria-hidden', 'true');
        wrap.dataset.fileIcon = icon.name;
        wrap.innerHTML = icon.svg;
        link.prepend(wrap);
      }
    }
  }
  for (const img of root.querySelectorAll<HTMLImageElement>('img[data-file]')) {
    if (img.dataset.embedded) continue;
    img.dataset.embedded = '1';
    img.setAttribute('loading', 'lazy');
    img.addEventListener('error', () => img.replaceWith(unavailable(img.dataset.file ?? '')), { once: true });
  }
}

export function fileEmbeds(node: HTMLElement, _html?: string) {
  embedFiles(node);
  return { update: () => embedFiles(node) };
}
