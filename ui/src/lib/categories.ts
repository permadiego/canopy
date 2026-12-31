// Categorías (ids fijos del contrato). Colores pensados para leerse en ambos temas.

export interface Category {
  id: number;
  name: string;
  color: string;
}

export const CATEGORIES: Category[] = [
  { id: 0, name: 'Sin extensión', color: '#9aa1ab' },
  { id: 1, name: 'Vídeo', color: '#e5484d' },
  { id: 2, name: 'Audio', color: '#e36fc7' },
  { id: 3, name: 'Imagen', color: '#3fb950' },
  { id: 4, name: 'Comprimido', color: '#f0a020' },
  { id: 5, name: 'Imagen de disco', color: '#9d6cf2' },
  { id: 6, name: 'Código', color: '#22b8b0' },
  { id: 7, name: 'Documento', color: '#4a8cf0' },
  { id: 8, name: 'Programa', color: '#e2703a' },
  { id: 9, name: 'Datos', color: '#c4a46a' },
  { id: 10, name: 'Temporal', color: '#a7b34a' },
  { id: 11, name: 'Sistema', color: '#5f6f94' },
  { id: 12, name: 'Otro', color: '#737b86' },
];

export function categoryName(id: number): string {
  return CATEGORIES[id]?.name ?? 'Otro';
}
