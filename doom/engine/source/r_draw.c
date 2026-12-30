/* Emacs style mode select   -*- C++ -*-
 *-----------------------------------------------------------------------------
 *
 *
 *  PrBoom: a Doom port merged with LxDoom and LSDLDoom
 *  based on BOOM, a modified and improved DOOM engine
 *  Copyright (C) 1999 by
 *  id Software, Chi Hoang, Lee Killough, Jim Flynn, Rand Phares, Ty Halderman
 *  Copyright (C) 1999-2000 by
 *  Jess Haas, Nicolas Kalkhof, Colin Phipps, Florian Schulze
 *  Copyright 2005, 2006 by
 *  Florian Schulze, Colin Phipps, Neil Stevens, Andrey Budko
 *
 *  This program is free software; you can redistribute it and/or
 *  modify it under the terms of the GNU General Public License
 *  as published by the Free Software Foundation; either version 2
 *  of the License, or (at your option) any later version.
 *
 *  This program is distributed in the hope that it will be useful,
 *  but WITHOUT ANY WARRANTY; without even the implied warranty of
 *  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 *  GNU General Public License for more details.
 *
 *  You should have received a copy of the GNU General Public License
 *  along with this program; if not, write to the Free Software
 *  Foundation, Inc., 59 Temple Place - Suite 330, Boston, MA
 *  02111-1307, USA.
 *
 * DESCRIPTION:
 *      The actual span/column drawing functions.
 *      Here find the main potential for optimization,
 *       e.g. inline assembly, different algorithms.
 *
 *-----------------------------------------------------------------------------*/

#include "r_main.h"
#include "r_draw.h"
#include "v_video.h"
#include "gba_functions.h"
#include "global_data.h"
#include "vram_spare.h"

//
// All drawing to the view buffer is accomplished in this file.
// The other refresh files only know about ccordinates,
//  not the architecture of the frame buffer.
// Conveniently, the frame buffer is a linear one,
//  and we need only the base address,
//  and the total size == width*height*depth/8.,
//


//
// Spectre/Invisibility.
//




void R_SetDefaultDrawColumnVars(draw_column_vars_t *dcvars)
{
    dcvars->x = dcvars->yl = dcvars->yh = 0;
    dcvars->iscale = dcvars->texturemid = 0;
    dcvars->source = NULL;
    dcvars->colormap = colormaps;
}

#if DOOM_WIDE
/* Changed for the H92 port: the tables of tables.c for 320 columns, by the formulas of DOOM's R_InitTextureMapping. For 160 they give those of tables.c. */
static void R_InitWideTables(void)
{
    const fixed_t center = (VIEWCOLUMNS / 2) << FRACBITS;
    const fixed_t focal = FixedDiv(center, finetangent[FINEANGLES / 4 + FINEANGLES / 8]);
    short* const tox = vram1_spare->viewangletox;

    for (int i = 0; i < 4096; i++)
    {
        const fixed_t t = finetangent[i];

        if (t > 2 * FRACUNIT)
            tox[i] = -1;
        else if (t < -2 * FRACUNIT)
            tox[i] = VIEWCOLUMNS + 1;
        else
        {
            const int x = (center - FixedMul(t, focal) + FRACUNIT - 1) >> FRACBITS;
            tox[i] = x < -1 ? -1 : x > VIEWCOLUMNS + 1 ? VIEWCOLUMNS + 1 : x;
        }
    }

    //The first angle, from the left, that is at column x or before it. The angles go on to the left as x goes down.
    for (int x = VIEWCOLUMNS, i = 0; x >= 0; x--)
    {
        while (tox[i] > x)
            i++;

        vram1_spare->xtoviewangle[x] = ((angle_t)i << ANGLETOFINESHIFT) - ANG90;

        if (x < VIEWCOLUMNS)
            vram1_spare->distscale[x] = FixedDiv(FRACUNIT, D_abs(finecosine[vram1_spare->xtoviewangle[x] >> ANGLETOFINESHIFT]));
    }

    for (int i = 0; i < 4096; i++)
        tox[i] = tox[i] < 0 ? 0 : tox[i] > VIEWCOLUMNS ? VIEWCOLUMNS : tox[i];
}
#endif

//
// R_InitBuffer
// Creats lookup tables that avoid
//  multiplies and other hazzles
//  for getting the framebuffer address
//  of a pixel to draw.
//

void R_InitBuffer()
{
    // Same with base row offset.
    drawvars.byte_topleft = _g->screens[0].data;


    //Copy lookup tables to fast VRAM.
#if DOOM_WIDE
    R_InitWideTables();
#else
    BlockCopy(vram1_spare->xtoviewangle, xtoviewangle, sizeof(vram1_spare->xtoviewangle));
    BlockCopy(vram1_spare->distscale, distscale, sizeof(vram1_spare->distscale));
#endif

    BlockCopy(vram1_spare->yslope, yslope, sizeof(vram1_spare->yslope));

    //All light level colormaps.
    BlockCopy(vram_tail->lightColormaps, colormaps, sizeof(vram_tail->lightColormaps));

    for(int i = 0; i < VIEWCOLUMNS; i++)
        oam_spare->negonearray[i] = -1;

    for(int i = 0; i < VIEWCOLUMNS; i++)
        oam_spare->screenheightarray[i] = viewheight;

    _g->tmbbox = oam_spare->tmpbbox;
}
